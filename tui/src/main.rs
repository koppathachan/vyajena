//! `vyajena-tui`: a terminal chat client over the device core (native-clients
//! D6). It opens a [`client::Client`] at a data directory, optionally registers
//! from an invite, starts the engine, and runs a full-screen ratatui UI: a
//! chat list, a live conversation pane, a composer and a status line. The core
//! does all protocol work; this binary only folds events into [`app::App`] and
//! runs the composer's sends.
//!
//! Usage:
//!   vyajena-tui --data-dir <dir> [--invite <invite-file>]
//!
//! See README.md for the throwaway-server workflow.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use client::keystore::{FileKeyStore, KeyFileOptIn, KeyStore};
use client::{Client, ClientConfig, EventStream};
use ratatui::crossterm::event::{Event as TermEvent, KeyEventKind};
use tokio::sync::mpsc;
use tui::app::{Action, App};
use tui::ui;

struct Args {
    data_dir: PathBuf,
    invite: Option<PathBuf>,
}

fn parse_args() -> Result<Args> {
    let mut data_dir = None;
    let mut invite = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data-dir" => {
                data_dir = Some(PathBuf::from(
                    args.next().context("--data-dir needs a path")?,
                ));
            }
            "--invite" => {
                invite = Some(PathBuf::from(args.next().context("--invite needs a path")?));
            }
            "-h" | "--help" => {
                println!("usage: vyajena-tui --data-dir <dir> [--invite <invite-file>]");
                std::process::exit(0);
            }
            other => bail!("unknown argument {other:?}"),
        }
    }
    Ok(Args {
        data_dir: data_dir.context("--data-dir <dir> is required")?,
        invite,
    })
}

/// Resolves an invite file to the raw `InvitePayload` bytes `register` expects,
/// accepting either the base64url text form (what the server logs / an admin
/// shares) or raw payload bytes.
fn resolve_invite(raw: Vec<u8>) -> Vec<u8> {
    if let Ok(text) = std::str::from_utf8(&raw)
        && let Ok(bytes) = client::identity::payload::from_text(text)
        && client::identity::Invite::decode(&bytes).is_ok()
    {
        return bytes;
    }
    raw
}

/// Opens the core with a 0600 key file under the data directory (native-clients:
/// an explicit key file, never silently).
async fn open_client(data_dir: &std::path::Path) -> Result<(Client, EventStream)> {
    let opt_in = KeyFileOptIn::new(data_dir.join("keys"));
    let store: Arc<dyn KeyStore> =
        Arc::new(FileKeyStore::open(&opt_in).context("opening the key file")?);
    let mut client = Client::open(ClientConfig::new(data_dir, store))
        .await
        .context("opening the core")?;
    let events = client.take_events().context("the event stream")?;
    Ok((client, events))
}

#[tokio::main]
async fn main() -> Result<()> {
    // Logging to a file would clutter the UI; send it nowhere unless RUST_LOG is
    // set, and then to stderr (ids/sizes only, never content).
    if std::env::var_os("RUST_LOG").is_some() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
            .with_writer(std::io::stderr)
            .try_init();
    }

    let args = parse_args()?;
    let (client, mut events) = open_client(&args.data_dir).await?;

    if client.user_id()?.is_none() {
        let invite = args
            .invite
            .context("this device is not registered — pass --invite <file>")?;
        let raw = std::fs::read(&invite)
            .with_context(|| format!("reading the invite {}", invite.display()))?;
        // Accept either the base64url text form (what the server logs / an admin
        // shares) or raw payload bytes.
        let payload = resolve_invite(raw);
        let user = client.register(&payload).await.context("registering")?;
        eprintln!("registered as {user}");
    }
    client.start().await.context("starting the engine")?;

    run_ui(client, &mut events).await
}

async fn run_ui(client: Client, events: &mut EventStream) -> Result<()> {
    // A blocking thread reads terminal events into an async channel.
    let (key_tx, mut key_rx) = mpsc::unbounded_channel::<TermEvent>();
    std::thread::spawn(move || {
        while let Ok(event) = ratatui::crossterm::event::read() {
            if key_tx.send(event).is_err() {
                break;
            }
        }
    });

    let mut terminal = ratatui::init();
    let mut app = App::new();
    // Show who this device is in the status line, so the operator can tell which
    // user they are driving.
    if let Ok(Some(user)) = client.user_id() {
        app.set_identity(user.to_string());
    }
    let result = ui_loop(&mut terminal, &mut app, &client, events, &mut key_rx).await;
    ratatui::restore();
    result
}

async fn ui_loop(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    client: &Client,
    events: &mut EventStream,
    key_rx: &mut mpsc::UnboundedReceiver<TermEvent>,
) -> Result<()> {
    loop {
        // Reload what the state marked stale, then draw.
        if app.chats_dirty {
            app.set_chats(client.chats().unwrap_or_default());
        }
        if app.messages_dirty {
            let messages = client.history_in(app.selected, 200).unwrap_or_default();
            app.set_messages(messages);
        }
        terminal.draw(|frame| ui::draw(frame, app))?;

        tokio::select! {
            key = key_rx.recv() => {
                let Some(TermEvent::Key(key)) = key else { continue };
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                match app.on_key(key) {
                    Action::SendText(text) => {
                        if let Err(error) = client.send_message_in(app.selected, &text, &[], None) {
                            app.status_line = Some(format!("send failed: {error}"));
                        }
                    }
                    Action::Quit => break,
                    Action::None => {}
                }
            }
            event = events.next() => {
                match event {
                    Some(event) => app.on_event(&event),
                    None => break,
                }
            }
        }

        if app.should_quit {
            break;
        }
    }
    Ok(())
}
