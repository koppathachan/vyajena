//! `refereed`: the game referee's long-lived daemon (change `game-referee`,
//! design D1). A headless [`client::Client`] on a file-backed keystore that
//! connects to its own game server, joins game groups as an ordinary non-playing
//! MLS member, folds their `GameEvent`s with the shared `games-engine`, and
//! persists the authoritative result and running player statistics to its own
//! [`referee::Store`].
//!
//! It is additive, never authoritative over play: it only reads the device
//! core's folded game views and records the finished ones. It folds and scores
//! ONLY game-marked groups — chat groups are skipped entirely.
//!
//! Usage:
//!   refereed --config <path.toml>
//!
//! See `refereed.example.toml` for the config shape.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use client::games::{GameOutcome, GameView};
use client::keystore::{FileKeyStore, KeyFileOptIn};
use client::{ChatId, Client, ClientConfig};
use games_engine::GameResult;
use referee::{FinishedGame, Store};
use serde::Deserialize;
use tracing::{info, warn};

/// The `vyajena.v1.GameKind` value for Dots and Boxes (1).
const DOTS_AND_BOXES: i64 = 1;

const USAGE: &str = "usage: refereed --config <path.toml>";

/// The daemon's on-disk configuration (TOML).
#[derive(Debug, Deserialize)]
struct Config {
    /// The device core's data directory (its SQLite store and media cache).
    data_dir: PathBuf,
    /// The file-backed keystore path (stable across restarts, so the referee is
    /// the same MLS member every run).
    key_file: PathBuf,
    /// The referee's own score store (SQLite).
    store_path: PathBuf,
    /// A vyajena invite in text form (base64url, as the server prints it), used
    /// only on first run to register on the game server. Omitted once the identity
    /// is on disk.
    #[serde(default)]
    invite: Option<String>,
    /// The `tracing` `EnvFilter` string.
    #[serde(default = "default_log")]
    log: String,
}

fn default_log() -> String {
    "refereed=info,client=warn".to_owned()
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("refereed: {error:#}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<()> {
    let config = load_config()?;

    let filter = tracing_subscriber::EnvFilter::try_new(&config.log)
        .with_context(|| format!("invalid log filter {:?}", config.log))?;
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    let mut client = open_client(&config.data_dir, &config.key_file).await?;
    register_if_needed(&client, config.invite.as_deref()).await?;

    let mut events = client
        .take_events()
        .context("the client has no event stream")?;

    client.start().await.context("starting the referee")?;
    info!("referee started");

    let mut store = open_store(&config.store_path)?;

    sweep(&client, &mut store, &config.store_path);

    loop {
        tokio::select! {
            event = events.next() => match event {
                Some(_) => sweep(&client, &mut store, &config.store_path),
                None => {
                    warn!("event stream ended");
                    break;
                }
            },
            () = shutdown_signal() => {
                info!("shutdown signal received");
                break;
            }
        }
    }

    client.stop();
    info!("referee stopped");
    Ok(())
}

/// Parses `--config <path>` from the process arguments.
fn load_config() -> Result<Config> {
    let mut args = std::env::args().skip(1);
    let path = match args.next().as_deref() {
        Some("--config") => args.next().context(USAGE)?,
        Some("-h" | "--help") | None => bail!("{USAGE}"),
        Some(other) => bail!("unexpected argument {other:?}\n{USAGE}"),
    };
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading the config {path:?}"))?;
    toml::from_str(&text).with_context(|| format!("parsing the config {path:?}"))
}

/// Opens the device core on the file keystore at `key_file` and the data
/// directory `data_dir`, on the system clock. Reuses an identity already on disk.
async fn open_client(data_dir: &Path, key_file: &Path) -> Result<Client> {
    let keys = FileKeyStore::open(&KeyFileOptIn::new(key_file.to_path_buf()))
        .context("opening the referee keystore")?;
    Client::open(ClientConfig::new(data_dir.to_path_buf(), Arc::new(keys)))
        .await
        .context("opening the referee client")
}

/// Registers from the config invite on the first run; skips when this device
/// already has an identity on disk (a prior run's keystore + store).
async fn register_if_needed(client: &Client, invite: Option<&str>) -> Result<()> {
    if client.user_id().context("reading the account")?.is_some() {
        info!("reusing the existing referee identity");
        return Ok(());
    }
    let invite = invite.context(
        "the referee is not registered and no `invite` is set in the config (needed on first run)",
    )?;
    let payload =
        client::identity::payload::from_text(invite).context("decoding the config invite")?;
    let user = client
        .register(&payload)
        .await
        .context("registering the referee")?;
    info!(user = %user, "referee registered");
    Ok(())
}

/// Opens the referee's score store, logging the open.
fn open_store(path: &Path) -> Result<Store> {
    let store = Store::open(path).context("opening the referee score store")?;
    info!("referee store open");
    Ok(store)
}

/// Folds every game-marked group to its finished state and records each finished
/// game. Idempotent: already-recorded games are no-ops. Non-game chats are
/// skipped. A store failure reopens the store; a core failure is logged and the
/// sweep carries on.
fn sweep(client: &Client, store: &mut Store, store_path: &Path) {
    let chats = match client.chats() {
        Ok(chats) => chats,
        Err(error) => {
            warn!(%error, "listing chats failed");
            return;
        }
    };
    for chat in chats {
        match client.is_game_chat(chat.id) {
            Ok(true) => record_chat(client, store, store_path, chat.id),
            Ok(false) => {}
            Err(error) => warn!(chat = chat.id.0, %error, "reading the chat kind failed"),
        }
    }
}

/// Records every finished game in one game group.
fn record_chat(client: &Client, store: &mut Store, store_path: &Path, chat: ChatId) {
    let games = match client.games_in_chat(chat) {
        Ok(games) => games,
        Err(error) => {
            warn!(chat = chat.0, %error, "listing games failed");
            return;
        }
    };
    for game_id in games {
        let view = match client.game_state(chat, game_id) {
            Ok(Some(view)) => view,
            Ok(None) => continue,
            Err(error) => {
                warn!(chat = chat.0, %error, "reading the game failed");
                continue;
            }
        };
        if !view.finished {
            continue;
        }
        let Some(finished) = finished_from_view(&view) else {
            warn!(chat = chat.0, "a finished game has no outcome");
            continue;
        };
        record(store, store_path, &view, &finished);
    }
}

/// Records `finished`, reopening the store once on a write failure.
fn record(store: &mut Store, store_path: &Path, view: &GameView, finished: &FinishedGame) {
    match store.record_finished_game(finished) {
        Ok(true) => info!(
            outcome = outcome_label(view),
            players = finished.players.len(),
            "recorded a finished game",
        ),
        Ok(false) => {}
        Err(error) => {
            warn!(%error, "recording the game failed, reopening the store");
            match Store::open(store_path) {
                Ok(reopened) => *store = reopened,
                Err(error) => warn!(%error, "reopening the store failed"),
            }
        }
    }
}

/// A one-word label for a finished game's outcome, for logging (never content).
fn outcome_label(view: &GameView) -> &'static str {
    match view.outcome {
        Some(GameOutcome::Winner(_)) => "winner",
        Some(GameOutcome::Tie(_)) => "tie",
        Some(GameOutcome::NoContest) => "no-contest",
        None => "unknown",
    }
}

/// Maps the device core's finished-game view into the referee's persisted form —
/// the one client-coupled step, deliberately outside the `referee` library
/// (design D1/D3). Returns `None` if a finished game somehow carries no outcome.
fn finished_from_view(view: &GameView) -> Option<FinishedGame> {
    let scores: Vec<(String, u32)> = view
        .scores
        .iter()
        .map(|s| (s.user.to_string(), s.boxes))
        .collect();
    let result = match view.outcome.clone()? {
        GameOutcome::Winner(user) => GameResult::Winner(user.to_string()),
        GameOutcome::Tie(users) => GameResult::Tie(users.iter().map(|u| u.to_string()).collect()),
        GameOutcome::NoContest => GameResult::NoContest,
    };
    Some(FinishedGame::from_engine(
        view.game_id.to_vec(),
        DOTS_AND_BOXES,
        &scores,
        &result,
    ))
}

/// Resolves on Ctrl-C or, on Unix, SIGTERM.
async fn shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = match signal(SignalKind::terminate()) {
            Ok(term) => term,
            Err(error) => {
                warn!(%error, "installing the SIGTERM handler failed");
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            result = tokio::signal::ctrl_c() => {
                if let Err(error) = result {
                    warn!(%error, "waiting for Ctrl-C failed");
                }
            }
            _ = term.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        if let Err(error) = tokio::signal::ctrl_c().await {
            warn!(%error, "waiting for Ctrl-C failed");
        }
    }
}
