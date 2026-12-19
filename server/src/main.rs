//! The server binary:
//!
//! - `server --config <file.toml> [--push <push.toml>]` runs the server until
//!   `SIGTERM` or Ctrl-C; with `--push`, wake pings go to FCM / APNs
//!   (server-runtime: Push provider interface), else they are only logged.
//! - `server egress-proxy --listen <addr>` runs the CONNECT proxy to the push
//!   hosts (server-runtime: Egress proxy).
//! - `server snapshot --config <file.toml> --to <file>` writes a consistent
//!   snapshot of the server's database to a new file (mode 0600) while the
//!   Server keeps running (server-deployment: Database snapshot).
//! - `server admin-reset --config <file.toml> [--passphrase <p>]` is the local
//!   break-glass reset for a locked-out admin (admin-recovery: Operator
//!   break-glass reset). It opens the configured database directly, marks the
//!   admin removed and revokes the admin's devices and unused invites, so the
//!   next start re-mints a bootstrap invite. Host access is the authority; it
//!   has no network path.
//! - `server review-invite --config <file.toml>` prints the store reviewers'
//!   server's reusable admin invite payload, and nothing else, on stdout
//!   (server-deployment: Review admin invite hand-off). It refuses unless the
//!   config sets `[review] reusable_admin_invite = true`. Host access is the
//!   authority; there is no RPC for it.
//! - `server rotate-tls ...` rotates the TLS key (server-runtime: Rotation
//!   commands; change `tls-key-rotation`). On the host, with host access as the
//!   authority and no network path: `status --config <file> [--strand
//!   <user@server>|<peer server id>[,...]]` lists every device and federation
//!   link as ready, not ready or inactive and exits non-zero while one that is
//!   not named is not ready; `prepare --config <file>` makes the next key and
//!   prints its pin and the next sequence; `commit --config <file>
//!   <statement hex>` checks the signed statement and swaps the key in. On the
//!   owner's Mac, with the authority key file: `sign --key <file> --server-id
//!   <id> --seq <n> --spki <hex> [--next-authority <hex>]` prints the statement
//!   in hex, and `public --key <file>` the authority's public key in hex.

#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{Context, Result, bail};
use server::push::{LoggingProvider, Options, Providers, PushProvider, proxy};
use server::runtime::{Config, Server, SystemClock};
use server::store::snapshot;

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_ansi(std::io::IsTerminal::is_terminal(&std::io::stdout()))
        .with_env_filter(server::runtime::logging::filter())
        .init();

    // Config errors stop us here, before any key, database or port is touched
    // (server-runtime: Configuration).
    let (config, push) = match command_from_args()? {
        Command::EgressProxy { listen } => return egress_proxy(listen),
        Command::AdminReset { config, passphrase } => return admin_reset(config, passphrase),
        Command::ReviewInvite { config } => return review_invite(config),
        Command::RotateTls(rotate) => return rotate_tls(rotate),
        Command::Snapshot { config, to } => {
            let config = Config::load(&config)?;
            let written = snapshot::snapshot(&config.database_path, &to)
                .with_context(|| format!("writing a snapshot to {}", to.display()))?;
            tracing::info!(
                path = %written.path.display(),
                bytes = written.bytes,
                schema_version = written.schema_version,
                "database snapshot written"
            );
            return Ok(());
        }
        Command::Serve { config, push } => (Config::load(&config)?, push),
    };

    // Push errors stop us here too, before any key, database or port
    // (server-runtime: Push configuration).
    let push: Arc<dyn PushProvider> = match push {
        None => {
            tracing::info!("no --push: wake pings are only logged");
            Arc::new(LoggingProvider)
        }
        Some(path) => {
            let providers = Providers::load(&path, &Options::default())
                .with_context(|| format!("push config {}", path.display()))?;
            tracing::info!(
                fcm = providers.has_fcm(),
                apns = providers.has_apns(),
                "push providers (a platform without credentials only logs its pings)"
            );
            Arc::new(providers)
        }
    };

    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")?
        .block_on(async {
            let shutdown = shutdown_signal();
            let server = Server::start_with_push(config, Arc::new(SystemClock), push).await?;
            server.serve(shutdown).await?;
            Ok(())
        })
}

const USAGE: &str = "usage: Server --config <file.toml> [--push <push.toml>]
       server snapshot --config <file.toml> --to <file>
       server admin-reset --config <file.toml> [--passphrase <p>]
       server review-invite --config <file.toml>
       server rotate-tls status --config <file.toml> [--strand <user@server|peer>[,...]]
       server rotate-tls prepare --config <file.toml>
       server rotate-tls commit --config <file.toml> <statement hex>
       server rotate-tls sign --key <file> --server-id <id> --seq <n> --spki <hex> [--next-authority <hex>]
       server rotate-tls public --key <file>
       server egress-proxy --listen <addr>";

/// admin-recovery: Operator break-glass reset, run locally on the box. Opens the
/// configured database directly and marks the admin removed and
/// re-bootstrappable; the next start re-mints a bootstrap invite.
fn admin_reset(config: PathBuf, passphrase: Option<String>) -> Result<()> {
    let config = Config::load(&config)?;
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")?
        .block_on(async {
            let report = server::runtime::admin_reset::run(
                &config,
                passphrase.as_deref(),
                std::time::SystemTime::now(),
            )
            .await
            .context("admin reset")?;
            tracing::info!(
                admin = %report.admin,
                devices_revoked = report.devices_revoked,
                invites_revoked = report.invites_revoked,
                lobby_reseeded = report.lobby_reseeded,
                members_to_rejoin = report.members_to_rejoin,
                "admin reset: the admin is removed and re-bootstrappable"
            );
            // OQ2 (operator guidance only, no behaviour change): the next start
            // re-mints one bootstrap invite; after the admin re-registers and
            // re-creates the lobby, the members are re-added with a fresh
            // Welcome and every member sees a "safety number changed" re-trust
            // prompt.
            tracing::info!(
                "restart the server to re-mint the admin's bootstrap invite; after the admin \
                 re-registers and re-creates the lobby, every member is re-added and will be \
                 asked to re-trust the admin's new safety number, so warn them out of band"
            );
            Ok::<(), anyhow::Error>(())
        })
}

/// server-deployment: Review admin invite hand-off. Prints only the payload,
/// so `deploy.sh --review-invite` can write stdout straight to a file; logs no
/// code.
fn review_invite(config: PathBuf) -> Result<()> {
    let config = Config::load(&config)?;
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")?
        .block_on(async {
            let invite =
                server::runtime::review_invite::read(&config, std::time::SystemTime::now())
                    .await
                    .context("review invite")?;
            println!("{}", invite.payload_text());
            Ok(())
        })
}

/// server-runtime: Egress proxy, until `SIGTERM` or Ctrl-C.
fn egress_proxy(listen: std::net::SocketAddr) -> Result<()> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("starting the async runtime")?
        .block_on(async {
            let shutdown = shutdown_signal();
            let listener = tokio::net::TcpListener::bind(listen)
                .await
                .with_context(|| format!("binding {listen}"))?;
            tracing::info!(%listen, hosts = ?proxy::PUSH_HOSTS, "egress proxy listening");
            tokio::select! {
                _ = proxy::serve(listener, proxy::Rules::push_hosts()) => {}
                _ = shutdown => {}
            }
            Ok(())
        })
}

/// What the binary was asked to do.
enum Command {
    /// Run the server.
    Serve {
        config: PathBuf,
        push: Option<PathBuf>,
    },
    /// Run the egress proxy.
    EgressProxy { listen: std::net::SocketAddr },
    /// Write a database snapshot to `to`.
    Snapshot { config: PathBuf, to: PathBuf },
    /// Print the review server's reusable admin invite.
    ReviewInvite { config: PathBuf },
    /// Break-glass reset of the admin (admin-recovery).
    AdminReset {
        config: PathBuf,
        passphrase: Option<String>,
    },
    /// TLS key rotation (server-runtime: Rotation commands).
    RotateTls(RotateTls),
}

/// A `rotate-tls` subcommand.
enum RotateTls {
    Status {
        config: PathBuf,
        strand: Vec<String>,
    },
    Prepare {
        config: PathBuf,
    },
    Commit {
        config: PathBuf,
        statement: String,
    },
    Sign {
        key: PathBuf,
        server_id: String,
        seq: u64,
        spki: [u8; 32],
        next_authority: Option<[u8; 32]>,
    },
    Public {
        key: PathBuf,
    },
}

/// server-runtime: Rotation commands.
fn rotate_tls(command: RotateTls) -> Result<()> {
    use server::runtime::rotation;
    use server::runtime::server_keys::hex;
    match command {
        RotateTls::Status { config, strand } => {
            let config = Config::load(&config)?;
            let report = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .context("starting the async runtime")?
                .block_on(rotation::status(
                    &config,
                    std::time::SystemTime::now(),
                    &strand,
                ))
                .context("rotate-tls status")?;
            for line in report.lines() {
                println!("{line}");
            }
            if !report.passes() {
                bail!("a rotation now would strand a device or link that is not ready");
            }
            Ok(())
        }
        RotateTls::Prepare { config } => {
            let config = Config::load(&config)?;
            let prepared = rotation::prepare(&config.key_dir, &config.server_id)
                .context("rotate-tls prepare")?;
            println!("spki_sha256={}", hex(&prepared.spki_sha256));
            println!("seq={}", prepared.seq);
            Ok(())
        }
        RotateTls::Commit { config, statement } => {
            let config = Config::load(&config)?;
            let bytes = hex_bytes(&statement).context("the statement is not hex")?;
            let committed = rotation::commit(&config.key_dir, &config.server_id, &bytes)
                .context("rotate-tls commit")?;
            println!("spki_sha256={}", hex(&committed.spki_sha256));
            println!("seq={}", committed.seq);
            Ok(())
        }
        RotateTls::Sign {
            key,
            server_id,
            seq,
            spki,
            next_authority,
        } => {
            let authority = read_authority_key(&key)?;
            let statement = authority
                .sign(&server_id, seq, spki, next_authority)
                .context("signing the statement")?;
            println!("{}", hex(&statement.encode()));
            Ok(())
        }
        RotateTls::Public { key } => {
            println!("{}", hex(&read_authority_key(&key)?.public()));
            Ok(())
        }
    }
}

fn read_authority_key(path: &std::path::Path) -> Result<server::runtime::rotation::AuthorityKey> {
    let line = std::fs::read_to_string(path)
        .with_context(|| format!("reading the authority key {}", path.display()))?;
    server::runtime::rotation::AuthorityKey::from_line(&line)
        .with_context(|| format!("the authority key {}", path.display()))
}

/// Hex text as bytes.
fn hex_bytes(text: &str) -> Result<Vec<u8>> {
    let text = text.trim();
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        bail!("odd length or not ASCII");
    }
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            std::str::from_utf8(pair)
                .ok()
                .and_then(|pair| u8::from_str_radix(pair, 16).ok())
                .context("not a hex digit")
        })
        .collect()
}

fn hex32_after(
    args: &mut impl Iterator<Item = std::ffi::OsString>,
    flag: &str,
) -> Result<[u8; 32]> {
    let text = string_after(args, flag)?;
    server::runtime::server_keys::parse_hex32(&text)
        .with_context(|| format!("{flag} needs 64 hex digits"))
}

fn rotate_tls_from_args(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Command> {
    let action = args
        .next()
        .and_then(|a| a.into_string().ok())
        .context(format!(
            "rotate-tls needs status, prepare, commit, sign or public\n{USAGE}"
        ))?;
    let mut config = None;
    let mut strand = Vec::new();
    let mut statement = None;
    let mut key = None;
    let mut server_id = None;
    let mut seq = None;
    let mut spki = None;
    let mut next_authority = None;
    let host = matches!(action.as_str(), "status" | "prepare" | "commit");
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config") if host => config = Some(path_after(&mut args, "--config")?),
            Some("--strand") if action == "status" => strand.extend(
                string_after(&mut args, "--strand")?
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned),
            ),
            Some("--key") if !host => key = Some(path_after(&mut args, "--key")?),
            Some("--server-id") if action == "sign" => {
                server_id = Some(string_after(&mut args, "--server-id")?)
            }
            Some("--seq") if action == "sign" => {
                seq = Some(
                    string_after(&mut args, "--seq")?
                        .parse::<u64>()
                        .context("--seq needs a number")?,
                )
            }
            Some("--spki") if action == "sign" => spki = Some(hex32_after(&mut args, "--spki")?),
            Some("--next-authority") if action == "sign" => {
                next_authority = Some(hex32_after(&mut args, "--next-authority")?)
            }
            Some(text) if action == "commit" && !text.starts_with('-') && statement.is_none() => {
                statement = Some(text.to_owned())
            }
            _ => bail!("unknown argument {arg:?}\n{USAGE}"),
        }
    }
    let config = || config.clone().context("missing --config <file.toml>");
    let key = || key.clone().context("missing --key <file>");
    Ok(Command::RotateTls(match action.as_str() {
        "status" => RotateTls::Status {
            config: config()?,
            strand,
        },
        "prepare" => RotateTls::Prepare { config: config()? },
        "commit" => RotateTls::Commit {
            config: config()?,
            statement: statement.context("missing the statement (hex)")?,
        },
        "sign" => RotateTls::Sign {
            key: key()?,
            server_id: server_id.context("missing --server-id <id>")?,
            seq: seq.context("missing --seq <n>")?,
            spki: spki.context("missing --spki <hex>")?,
            next_authority,
        },
        "public" => RotateTls::Public { key: key()? },
        other => bail!("unknown rotate-tls action {other:?}\n{USAGE}"),
    }))
}

fn command_from_args() -> Result<Command> {
    let mut args = std::env::args_os().skip(1).peekable();
    let sub = args.peek().and_then(|a| a.to_str()).map(str::to_owned);
    let snapshot = sub.as_deref() == Some("snapshot");
    let egress = sub.as_deref() == Some("egress-proxy");
    let reset = sub.as_deref() == Some("admin-reset");
    let review = sub.as_deref() == Some("review-invite");
    if sub.as_deref() == Some("rotate-tls") {
        args.next();
        return rotate_tls_from_args(args);
    }
    if snapshot || egress || reset || review {
        args.next();
    }
    let mut config = None;
    let mut to = None;
    let mut push = None;
    let mut listen = None;
    let mut passphrase = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--config") if !egress => config = Some(path_after(&mut args, "--config")?),
            Some("--to") if snapshot => to = Some(path_after(&mut args, "--to")?),
            Some("--passphrase") if reset => {
                passphrase = Some(string_after(&mut args, "--passphrase")?)
            }
            Some("--push") if !snapshot && !egress && !reset && !review => {
                push = Some(path_after(&mut args, "--push")?)
            }
            Some("--listen") if egress => {
                let text = path_after(&mut args, "--listen")?;
                listen =
                    Some(text.to_string_lossy().parse().with_context(|| {
                        format!("--listen {text:?} is not an address and port")
                    })?);
            }
            Some("--help" | "-h") => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            _ => bail!("unknown argument {arg:?}\n{USAGE}"),
        }
    }
    if egress {
        return Ok(Command::EgressProxy {
            listen: listen.context("missing --listen <addr>")?,
        });
    }
    let config = config.context("missing --config <file.toml>")?;
    Ok(if snapshot {
        Command::Snapshot {
            config,
            to: to.context("missing --to <file>")?,
        }
    } else if reset {
        Command::AdminReset { config, passphrase }
    } else if review {
        Command::ReviewInvite { config }
    } else {
        Command::Serve { config, push }
    })
}

/// The string value after `flag`.
fn string_after(args: &mut impl Iterator<Item = std::ffi::OsString>, flag: &str) -> Result<String> {
    match args.next() {
        Some(value) => value
            .into_string()
            .map_err(|_| anyhow::anyhow!("{flag} needs a text value")),
        None => bail!("{flag} needs a value"),
    }
}

fn path_after(args: &mut impl Iterator<Item = std::ffi::OsString>, flag: &str) -> Result<PathBuf> {
    match args.next() {
        Some(value) => Ok(PathBuf::from(value)),
        None => bail!("{flag} needs a file path"),
    }
}

/// Installs the `SIGINT` (Ctrl-C) and `SIGTERM` handlers now, before the
/// "listening" line, so a signal sent once that line is out always stops the
/// server cleanly (server-runtime: Graceful stop). Resolves on the first one.
fn shutdown_signal() -> impl Future<Output = ()> {
    #[cfg(unix)]
    let signals = {
        use tokio::signal::unix::{SignalKind, signal};
        signal(SignalKind::interrupt()).and_then(|int| Ok((int, signal(SignalKind::terminate())?)))
    };
    async move {
        #[cfg(unix)]
        match signals {
            Ok((mut int, mut term)) => {
                tokio::select! {
                    _ = int.recv() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        tracing::info!("shutting down");
    }
}
