//! The line-script language the `vyajena-bot` binary runs on top of [`Driver`]
//! (native-clients D4). One line is one command: `#` comments and blank lines
//! are ignored; tokens are whitespace-separated and, where noted, the rest of
//! the line is a single free-text argument. A failed `expect`, a `wait`
//! timeout, or any core error stops the script with an error, which the binary
//! turns into a non-zero exit (native-clients: A bot script can wait on and
//! assert about events).
//!
//! The grammar is a convenience for the binary; the capabilities, not the exact
//! spelling, are what the spec fixes.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use client::keystore::{FileKeyStore, KeyFileOptIn, KeyStore};
use client::{ChatId, ClientConfig, ClientError, MessageId};

use crate::{Driver, DriverError, WaitFor, body_kind, parse_user, text_of};

/// A script that failed on a particular line.
#[derive(Debug, thiserror::Error)]
#[error("line {line}: {source}")]
pub struct ScriptError {
    /// The 1-based line number.
    pub line: usize,
    /// What went wrong there.
    #[source]
    pub source: CmdError,
}

/// Why one command failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CmdError {
    /// The core (or the driver) returned an error.
    #[error(transparent)]
    Driver(#[from] DriverError),
    /// The command word is not known.
    #[error("unknown command {0:?}")]
    Unknown(String),
    /// The command was used wrongly.
    #[error("usage: {0}")]
    Usage(&'static str),
    /// A command needs a device but none is open.
    #[error("no device is open yet — run `open <data-dir>` first")]
    NotOpened,
    /// A file could not be read or written.
    #[error("i/o error on {path:?}: {source}")]
    Io {
        /// The path involved.
        path: String,
        /// The underlying error.
        #[source]
        source: std::io::Error,
    },
    /// A numeric argument did not parse.
    #[error("expected a number, got {0:?}")]
    NotANumber(String),
}

fn io_err(path: &str) -> impl FnOnce(std::io::Error) -> CmdError + '_ {
    move |source| CmdError::Io {
        path: path.to_owned(),
        source,
    }
}

fn client_err(e: impl Into<ClientError>) -> CmdError {
    CmdError::Driver(DriverError::Client(e.into()))
}

/// Lowercase hex of a device id, for display.
fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Splits a line into its first whitespace-delimited token and the trimmed
/// remainder (the free-text argument, possibly empty).
fn split1(line: &str) -> (&str, &str) {
    match line.split_once(char::is_whitespace) {
        Some((head, rest)) => (head, rest.trim()),
        None => (line, ""),
    }
}

/// The state a running script carries: the one open device and the chat that
/// `send`/`history`/`members` act on by default (the lobby until changed).
pub struct Runner {
    driver: Option<Driver>,
    chat: ChatId,
}

impl Default for Runner {
    fn default() -> Self {
        Self::new()
    }
}

impl Runner {
    /// A runner with no device open yet.
    pub fn new() -> Self {
        Self {
            driver: None,
            chat: ChatId::MAIN,
        }
    }

    fn driver(&self) -> Result<&Driver, CmdError> {
        self.driver.as_ref().ok_or(CmdError::NotOpened)
    }

    fn driver_mut(&mut self) -> Result<&mut Driver, CmdError> {
        self.driver.as_mut().ok_or(CmdError::NotOpened)
    }

    /// Runs one already-trimmed, non-empty, non-comment line.
    pub async fn run_line(&mut self, line: &str) -> Result<(), CmdError> {
        let (cmd, arg) = split1(line);
        match cmd {
            "open" => self.open(arg).await,
            "register" => {
                let bytes = crate::resolve_invite(read_file(arg)?);
                let user = self.driver()?.register(&bytes).await?;
                println!("registered {user}");
                Ok(())
            }
            "link-request" => {
                if arg.is_empty() {
                    return Err(CmdError::Usage("link-request <out-file>"));
                }
                let request = self.driver()?.link_request().await?;
                std::fs::write(arg, &request).map_err(io_err(arg))?;
                println!("link-request written to {arg}");
                Ok(())
            }
            "approve-link" => {
                let (in_path, out_path) = split1(arg);
                if in_path.is_empty() || out_path.is_empty() {
                    return Err(CmdError::Usage(
                        "approve-link <request-file> <approval-file>",
                    ));
                }
                let request = read_file(in_path)?;
                let approval = self.driver()?.approve_link(&request).await?;
                std::fs::write(out_path, &approval).map_err(io_err(out_path))?;
                println!("approval written to {out_path}");
                Ok(())
            }
            "complete-link" => {
                let approval = read_file(arg)?;
                let user = self.driver()?.complete_link(&approval).await?;
                println!("linked as {user}");
                Ok(())
            }
            "start" => {
                self.driver()?.start().await?;
                Ok(())
            }
            "stop" => {
                self.driver()?.stop();
                Ok(())
            }
            "create-group" => {
                self.driver()?.create_group().await?;
                Ok(())
            }
            "invite" => {
                let (username, path) = split1(arg);
                if username.is_empty() || path.is_empty() {
                    return Err(CmdError::Usage("invite <username> <out-file>"));
                }
                let info = self.driver()?.create_invite(username).await?;
                // Write the shareable base64url text form (what the server logs
                // and an admin pastes); `register` accepts text or raw bytes.
                let text = client::identity::payload::to_text(&info.payload);
                std::fs::write(path, &text).map_err(io_err(path))?;
                println!("invited {username}");
                Ok(())
            }
            "add-user" => {
                let user = parse_user(arg)?;
                self.driver()?.add_user(&user).await?;
                Ok(())
            }
            "remove-user" => {
                let user = parse_user(arg)?;
                self.driver()?.remove_user(&user).await?;
                Ok(())
            }
            "named-group" => self.named_group(arg).await,
            "add-to-group" => {
                let user = parse_user(arg)?;
                let chat = self.chat;
                self.driver()?.add_to_group(chat, &user).await?;
                Ok(())
            }
            "remove-from-group" => {
                let user = parse_user(arg)?;
                let chat = self.chat;
                self.driver()?.remove_from_group(chat, &user).await?;
                Ok(())
            }
            "open-dm" => {
                let user = parse_user(arg)?;
                let chat = self.driver()?.open_dm(&user).await?;
                self.chat = chat;
                println!("dm {}", chat.0);
                Ok(())
            }
            "select-lobby" => {
                self.chat = ChatId::MAIN;
                Ok(())
            }
            "select-chat" => {
                self.chat = ChatId(parse_i64(arg)?);
                Ok(())
            }
            "send" => {
                if arg.is_empty() {
                    return Err(CmdError::Usage("send <text...>"));
                }
                let id = self.driver()?.send(self.chat, arg)?;
                println!("sent {}", id.0);
                Ok(())
            }
            "send-image" => self.send_image(arg).await,
            "download-last" => self.download_last(arg).await,
            "history" => self.history(arg),
            "chats" => self.print_chats(),
            "members" => self.print_members(),
            "whoami" => self.whoami(),
            "wait" => self.wait(arg).await,
            "expect" => {
                if arg.is_empty() {
                    return Err(CmdError::Usage("expect <substring...>"));
                }
                self.driver()?.expect(arg)?;
                Ok(())
            }
            "sleep" => {
                tokio::time::sleep(Duration::from_millis(parse_u64(arg)?)).await;
                Ok(())
            }
            "echo" => {
                println!("{arg}");
                Ok(())
            }
            other => Err(CmdError::Unknown(other.to_owned())),
        }
    }

    async fn open(&mut self, dir: &str) -> Result<(), CmdError> {
        if dir.is_empty() {
            return Err(CmdError::Usage("open <data-dir>"));
        }
        let dir = PathBuf::from(dir);
        // native-clients: Clients store keys in an explicit 0600 key file. The
        // operator named the data directory; keys live in <data-dir>/keys.
        let opt_in = KeyFileOptIn::new(dir.join("keys"));
        let store: Arc<dyn KeyStore> = Arc::new(FileKeyStore::open(&opt_in).map_err(client_err)?);
        let driver = Driver::open(ClientConfig::new(dir, store)).await?;
        self.driver = Some(driver);
        self.chat = ChatId::MAIN;
        Ok(())
    }

    async fn named_group(&mut self, arg: &str) -> Result<(), CmdError> {
        let mut parts = arg.split_whitespace();
        let name = parts
            .next()
            .ok_or(CmdError::Usage("named-group <name> [user...]"))?;
        let members = parts.map(parse_user).collect::<Result<Vec<_>, _>>()?;
        let chat = self
            .driver()?
            .create_named_group(Some(name), &members)
            .await?;
        self.chat = chat;
        println!("group {}", chat.0);
        Ok(())
    }

    async fn send_image(&mut self, arg: &str) -> Result<(), CmdError> {
        let (path, caption) = split1(arg);
        if path.is_empty() {
            return Err(CmdError::Usage("send-image <file> [caption...]"));
        }
        let bytes = read_file(path)?;
        let caption = (!caption.is_empty()).then_some(caption);
        let id = self
            .driver()?
            .send_image(self.chat, &bytes, caption)
            .await?;
        println!("sent-image {}", id.0);
        Ok(())
    }

    async fn download_last(&mut self, path: &str) -> Result<(), CmdError> {
        if path.is_empty() {
            return Err(CmdError::Usage("download-last <out-file>"));
        }
        let id: MessageId = self
            .driver()?
            .last_message()
            .ok_or(CmdError::Driver(DriverError::NoMessage))?
            .id;
        let bytes = self.driver()?.download_image(id).await?;
        std::fs::write(path, &bytes).map_err(io_err(path))?;
        println!("downloaded {} bytes to {path}", bytes.len());
        Ok(())
    }

    fn history(&self, arg: &str) -> Result<(), CmdError> {
        let limit = if arg.is_empty() {
            20
        } else {
            parse_u64(arg)? as usize
        };
        for m in self.driver()?.history(self.chat, limit)? {
            println!("{} [{}] {}", m.sender, body_kind(&m), text_of(&m));
        }
        Ok(())
    }

    fn print_chats(&self) -> Result<(), CmdError> {
        for c in self.driver()?.chats()? {
            println!("{} {:?} unread={}", c.id.0, c.kind, c.unread);
        }
        Ok(())
    }

    fn print_members(&self) -> Result<(), CmdError> {
        let driver = self.driver()?;
        let members = if self.chat.is_main() {
            driver.members()?
        } else {
            driver.group_members(self.chat)?
        };
        for m in members {
            println!("{} {}", m.user, hex(&m.device));
        }
        Ok(())
    }

    fn whoami(&self) -> Result<(), CmdError> {
        let (user, device, admin) = self.driver()?.whoami()?;
        let user = user.map(|u| u.to_string()).unwrap_or_else(|| "-".into());
        let device = device.map(|d| hex(&d)).unwrap_or_else(|| "-".into());
        println!("user={user} device={device} admin={admin}");
        Ok(())
    }

    async fn wait(&mut self, arg: &str) -> Result<(), CmdError> {
        let (kind_tok, rest) = split1(arg);
        let kind = WaitFor::parse(kind_tok).ok_or(CmdError::Usage(
            "wait <message|connected|joined|members|chats|removed> [secs]",
        ))?;
        let event = if rest.is_empty() {
            self.driver_mut()?.wait_default(kind).await?
        } else {
            let secs = parse_u64(rest)?;
            self.driver_mut()?
                .wait(kind, Duration::from_secs(secs))
                .await?
        };
        if let Some(text) = self.driver()?.last_message_text()
            && matches!(event, client::Event::Message(_))
        {
            println!("message: {text}");
        }
        Ok(())
    }
}

fn read_file(path: &str) -> Result<Vec<u8>, CmdError> {
    if path.is_empty() {
        return Err(CmdError::Usage("<file> argument required"));
    }
    std::fs::read(path).map_err(io_err(path))
}

fn parse_u64(s: &str) -> Result<u64, CmdError> {
    s.parse().map_err(|_| CmdError::NotANumber(s.to_owned()))
}

fn parse_i64(s: &str) -> Result<i64, CmdError> {
    s.parse().map_err(|_| CmdError::NotANumber(s.to_owned()))
}

/// Runs a whole script, stopping at the first failing line.
pub async fn run_script(input: &str) -> Result<(), ScriptError> {
    let mut runner = Runner::new();
    for (i, raw) in input.lines().enumerate() {
        let line = match raw.split_once('#') {
            Some((before, _)) => before.trim(),
            None => raw.trim(),
        };
        if line.is_empty() {
            continue;
        }
        runner.run_line(line).await.map_err(|source| ScriptError {
            line: i + 1,
            source,
        })?;
    }
    Ok(())
}
