//! `vyajena-notify --config /etc/vyajena-notify/push.toml`: the loopback push
//! notifier (push-notifier). Loads the push credentials (owner-only, or it
//! refuses to start), takes its two sockets from systemd (or binds the config's
//! paths when run by hand), and serves `Notifier.Send` until `SIGTERM` or Ctrl-C.
//! It opens no TCP or UDP listener.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use notifier::{Core, Role, Settings, bind, serve, systemd_sockets};
use push::{Credentials, Options, Providers};

const USAGE: &str = "usage: vyajena-notify --config <push.toml>";

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let config = config_from_args()?;
    let settings = Settings::load(&config).with_context(|| format!("{}", config.display()))?;
    // push-notifier: Notifier is the only holder of push credentials. Loose
    // modes stop us here, before any socket.
    let credentials = Credentials::load(&settings.push.credentials_dir)?;
    let options = Options::default();
    let providers = Providers::new(credentials, &settings.push, &options)?;
    tracing::info!(
        fcm = providers.has_fcm(),
        apns = providers.has_apns(),
        proxy = settings.push.proxy.is_some(),
        "push providers (a platform without credentials is answered NO_CREDENTIALS)"
    );
    let core = Arc::new(Core::new(Arc::new(providers), options.max_wait)?);

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")?
        .block_on(async {
            let sockets = match systemd_sockets()? {
                Some(sockets) => {
                    tracing::info!("serving on the sockets systemd passed");
                    sockets
                }
                None => {
                    let sockets = vec![
                        (Role::Chat, bind(&settings.chat_socket)?),
                        (Role::Game, bind(&settings.game_socket)?),
                    ];
                    tracing::info!(
                        chat = %settings.chat_socket.display(),
                        game = %settings.game_socket.display(),
                        "serving on bound sockets"
                    );
                    sockets
                }
            };
            serve(sockets, core, shutdown_signal()).await?;
            tracing::info!("stopped");
            Ok(())
        })
}

fn config_from_args() -> Result<PathBuf> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag, path] if flag == "--config" => Ok(PathBuf::from(path)),
        _ => bail!("{USAGE}"),
    }
}

async fn shutdown_signal() {
    let ctrl_c = tokio::signal::ctrl_c();
    match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
        Ok(mut term) => {
            tokio::select! {
                _ = ctrl_c => {}
                _ = term.recv() => {}
            }
        }
        Err(_) => {
            let _ = ctrl_c.await;
        }
    }
}
