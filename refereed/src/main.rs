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
//! Since change `referee-game-push` it also sends the game pushes: it
//! announces its push key in each game group that names it, opens the sealed
//! registrations and pushes each player what they chose through the notifier's
//! `game.sock` ([`refereed::game_push`]).
//!
//! Since change `service-class-referee` it is the server's service account:
//! `refereed identity` makes its identity key and prints the public half for
//! the deploy, and it registers with `Devices.RegisterService` instead of an
//! invite. It sends no `Profile` and no read receipts.
//!
//! Usage:
//!   refereed --config <path.toml>
//!   refereed identity --config <path.toml>
//!
//! See `refereed.example.toml` for the config shape.

#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use std::time::{Duration, SystemTime};

use anyhow::{Context, Result, bail};
use client::games::{GameOutcome, GameView};
use client::keystore::{FileKeyStore, KeyFileOptIn};
use client::{ChatId, Client, ClientConfig, UserId};
use games_engine::GameResult;
use push::NotifierConfig;
use referee::{FinishedGame, Store};
use refereed::game_push::{GamePush, GamePushConfig};
use refereed::vyrds::Rules;
use serde::Deserialize;
use tracing::{info, warn};

/// The `vyajena.v1.GameKind` value for Dots and Boxes (1).
const DOTS_AND_BOXES: i64 = 1;

/// The longest wait between two sweeps.
const SWEEP_INTERVAL: Duration = Duration::from_secs(60);

const USAGE: &str = "usage: refereed [identity] --config <path.toml>";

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
    /// The game server's relay address, `host:port`, used on first run to
    /// register (service-accounts: Service device registers without an invite).
    #[serde(default)]
    relay_address: Option<String>,
    /// The game server's TLS pin: the SHA-256 of its SubjectPublicKeyInfo, as
    /// 64 hex characters.
    #[serde(default)]
    tls_pin: Option<String>,
    /// The service account's user id, `<username>@<server_id>`, as the game
    /// server's `[referee_account]` names it.
    #[serde(default)]
    user_id: Option<String>,
    /// Refused: the referee no longer registers with an invite.
    #[serde(default)]
    invite: Option<toml::Value>,
    /// The `tracing` `EnvFilter` string.
    #[serde(default = "default_log")]
    log: String,
    /// game-push: the notifier's game socket (`[notifier] socket`); without it
    /// pushes are only logged.
    #[serde(default)]
    notifier: Option<toml::Value>,
    /// game-push: `[game_push] enabled` and `app_ids` (design D15, D16).
    #[serde(default)]
    game_push: GamePushSection,
    /// vyrds-games: `[vyrds]`, the files the referee judges Vyrds games by;
    /// without it the referee plays no Vyrds.
    #[serde(default)]
    vyrds: Option<VyrdsSection>,
}

/// `[vyrds]` in `refereed.toml`. Relative paths are read from the folder of
/// the config file.
#[derive(Debug, Deserialize)]
struct VyrdsSection {
    /// The ruleset file a new game is pinned to.
    ruleset: PathBuf,
    /// The compiled word lists; a new game is pinned to the newest.
    word_lists: Vec<PathBuf>,
}

/// `[game_push]` in `refereed.toml`.
#[derive(Debug, Deserialize)]
struct GamePushSection {
    /// The rollback switch: `false` sends no hellos.
    #[serde(default = "default_true")]
    enabled: bool,
    /// The app ids the notifier serves.
    #[serde(default)]
    app_ids: Vec<String>,
}

impl Default for GamePushSection {
    fn default() -> Self {
        Self {
            enabled: true,
            app_ids: Vec::new(),
        }
    }
}

fn default_true() -> bool {
    true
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
    let (command, config) = load_config()?;
    if config.invite.is_some() {
        bail!(
            "`invite` is no longer used: the referee registers as the game server's service \
             account. Remove it, run `refereed identity --config <path>` and set \
             `relay_address`, `tls_pin` and `user_id`"
        );
    }
    if command == Command::Identity {
        return print_identity(&config.key_file);
    }

    let filter = tracing_subscriber::EnvFilter::try_new(&config.log)
        .with_context(|| format!("invalid log filter {:?}", config.log))?;
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(std::io::stderr)
        .init();

    let mut client = open_client(&config.data_dir, &config.key_file).await?;
    register_if_needed(&client, &config).await?;

    let mut events = client
        .take_events()
        .context("the client has no event stream")?;

    client.start().await.context("starting the referee")?;
    info!("referee started");

    let mut store = open_store(&config.store_path)?;

    let base = config_base();
    let notifier = NotifierConfig::from_toml(config.notifier.as_ref(), &base)
        .context("reading [notifier]")?
        .build();
    let mut game_push = GamePush::new(
        GamePushConfig {
            enabled: config.game_push.enabled,
            app_ids: config.game_push.app_ids.clone(),
        },
        notifier,
    );

    let rules = config
        .vyrds
        .as_ref()
        .map(|vyrds| {
            let word_lists: Vec<PathBuf> = vyrds
                .word_lists
                .iter()
                .map(|path| base.join(path))
                .collect();
            Rules::load(&base.join(&vyrds.ruleset), &word_lists)
        })
        .transpose()
        .context("reading [vyrds]")?;
    match &rules {
        Some(rules) => info!(?rules, "the referee plays Vyrds"),
        None => info!("no [vyrds] settings: the referee plays no Vyrds"),
    }
    let rules = rules.as_ref();

    sweep(&client, &mut store, &config.store_path);
    push_sweep(&mut game_push, &client, &store, rules).await;

    loop {
        let due = game_push.next_due().map_or(SWEEP_INTERVAL, |at| {
            at.duration_since(SystemTime::now())
                .unwrap_or_default()
                .min(SWEEP_INTERVAL)
        });
        tokio::select! {
            event = events.next() => match event {
                Some(_) => {
                    sweep(&client, &mut store, &config.store_path);
                    push_sweep(&mut game_push, &client, &store, rules).await;
                }
                None => {
                    warn!("event stream ended");
                    break;
                }
            },
            () = tokio::time::sleep(due) => push_sweep(&mut game_push, &client, &store, rules).await,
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

/// game-push: one pass of the push policy; a failure is logged and the next
/// event retries.
async fn push_sweep(
    game_push: &mut GamePush,
    client: &Client,
    store: &Store,
    rules: Option<&Rules>,
) {
    let now = SystemTime::now();
    if let Err(error) = game_push.sweep(client, store, now).await {
        warn!(%error, "game push sweep failed");
    }
    let turned = match refereed::vyrds::sweep(client, store, rules, now) {
        Ok(turned) => turned,
        Err(error) => {
            warn!(%error, "Vyrds sweep failed");
            return;
        }
    };
    refereed::vyrds::push_turns(game_push, store, &turned, now).await;
}

/// The directory relative paths in the config are read from.
fn config_base() -> PathBuf {
    std::env::args()
        .skip_while(|arg| arg != "--config")
        .nth(1)
        .and_then(|path| Path::new(&path).parent().map(Path::to_path_buf))
        .unwrap_or_default()
}

/// What the daemon was asked to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    /// Run the referee.
    Run,
    /// Print the identity public key, creating the key if missing.
    Identity,
}

/// Parses `[identity] --config <path>` from the process arguments.
fn load_config() -> Result<(Command, Config)> {
    let mut args = std::env::args().skip(1).peekable();
    let command = if args.peek().map(String::as_str) == Some("identity") {
        args.next();
        Command::Identity
    } else {
        Command::Run
    };
    let path = match args.next().as_deref() {
        Some("--config") => args.next().context(USAGE)?,
        Some("-h" | "--help") | None => bail!("{USAGE}"),
        Some(other) => bail!("unexpected argument {other:?}\n{USAGE}"),
    };
    if let Some(extra) = args.next() {
        bail!("unexpected argument {extra:?}\n{USAGE}");
    }
    let text =
        std::fs::read_to_string(&path).with_context(|| format!("reading the config {path:?}"))?;
    let config = toml::from_str(&text).with_context(|| format!("parsing the config {path:?}"))?;
    Ok((command, config))
}

/// service-accounts: `refereed identity`. Creates the identity key in the key
/// file if there is none and prints only its hex public key and the SHA-256
/// fingerprint of it, for the deploy to put in the game server's
/// `[referee_account]`. The private key never leaves the key file.
fn print_identity(key_file: &Path) -> Result<()> {
    let keys = FileKeyStore::open(&KeyFileOptIn::new(key_file.to_path_buf()))
        .context("opening the referee keystore")?;
    let identity = client::identity::keys::service_identity_key(&keys)
        .context("creating or reading the referee identity key")?;
    let public = identity.verifying_key().to_bytes();
    println!("identity_public_key = {}", hex(&public));
    println!(
        "fingerprint = {}",
        protocol::service_accounts::fingerprint(&public)
    );
    Ok(())
}

/// Lowercase hex of `bytes`.
fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// The 32 bytes of a 64-character hex TLS pin.
fn parse_pin(text: &str) -> Result<[u8; 32]> {
    let text = text.trim();
    if text.len() != 64 || !text.is_ascii() {
        bail!("`tls_pin` must be 64 hex characters");
    }
    let mut pin = [0u8; 32];
    for (index, byte) in pin.iter_mut().enumerate() {
        let pair = text
            .get(index * 2..index * 2 + 2)
            .context("`tls_pin` must be 64 hex characters")?;
        *byte = u8::from_str_radix(pair, 16).context("`tls_pin` must be 64 hex characters")?;
    }
    Ok(pin)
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

/// service-accounts: Service device registers without an invite. Registers
/// the device with `Devices.RegisterService` on the first run; skips when this
/// device already has an account on disk (a prior run's keystore + store).
async fn register_if_needed(client: &Client, config: &Config) -> Result<()> {
    if client.user_id().context("reading the account")?.is_some() {
        info!("reusing the existing referee account");
        return Ok(());
    }
    let missing = "the referee is not registered: set `relay_address`, `tls_pin` and `user_id` \
                   in the config (needed on first run)";
    let relay = config.relay_address.as_deref().context(missing)?;
    let pin = parse_pin(config.tls_pin.as_deref().context(missing)?)?;
    let user = UserId::parse(config.user_id.as_deref().context(missing)?)
        .context("`user_id` must be <username>@<server_id>")?;
    let user = client
        .register_service(relay, pin, &user)
        .await
        .context("registering the referee's device")?;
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
    let chats = match client.game_group_chats() {
        Ok(chats) => chats,
        Err(error) => {
            warn!(%error, "listing game groups failed");
            return;
        }
    };
    for chat in chats {
        record_chat(client, store, store_path, chat);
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
        Some(GameOutcome::Void) => "void",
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
        GameOutcome::Void => GameResult::Void,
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
