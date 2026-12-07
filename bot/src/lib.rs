//! A headless, scriptable driver over the vyajena2 device core
//! (native-clients: Native clients are thin consumers of the device core).
//!
//! [`Driver`] wraps one [`client::Client`] and drains its one ordered
//! [`client::Event`] stream into a log the driver can wait on. Every method
//! forwards to `Client`; the bot performs no MLS, signing or wire framing of
//! its own — the core does all of it (native-clients D1). The driver stores no
//! decrypted content and logs none; it surfaces message text only through the
//! values it returns to the caller (native-clients: Clients never store or log
//! decrypted content).
//!
//! The binary (`src/main.rs`) builds a line script on top of this; [`script`]
//! is the parser and executor it uses.

#![forbid(unsafe_code)]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use client::{
    Chat, ChatId, Client, ClientConfig, ClientError, ConnectionState, DeviceId, Event, Member,
    Message, MessageBody, MessageId, UserId,
};
use tokio::sync::Notify;

pub mod script;

/// Why a [`Driver`] call failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum DriverError {
    /// The core returned an error.
    #[error(transparent)]
    Client(#[from] ClientError),
    /// A `wait` did not see its event before the timeout.
    #[error("timed out after {0:?} waiting for {1}")]
    Timeout(Duration, String),
    /// An `expect` did not find its substring in the last message's text.
    #[error("expectation failed: {wanted:?} not in last message {got:?}")]
    Expect {
        /// The substring that was looked for.
        wanted: String,
        /// The text that was searched (empty if the last message had no text).
        got: String,
    },
    /// `expect` ran before any message was received.
    #[error("no message has been received to assert on")]
    NoMessage,
    /// A user id could not be parsed from `<username>@<server_id>`.
    #[error("not a user id (want <username>@<server>): {0:?}")]
    BadUserId(String),
}

/// The decrypted text of a message (a caption for media, empty for a body with
/// none). Used only to return to the caller for display/`expect`; the driver
/// keeps no content of its own.
pub fn text_of(message: &Message) -> String {
    match &message.body {
        MessageBody::Text(text) => text.clone(),
        MessageBody::Image(image) => image.caption.clone().unwrap_or_default(),
        MessageBody::Video(video) => video.caption.clone().unwrap_or_default(),
        _ => String::new(),
    }
}

/// A one-word label for a message body kind, for `history`/`chats` printing.
pub fn body_kind(message: &Message) -> &'static str {
    match &message.body {
        MessageBody::Text(_) => "text",
        MessageBody::Image(_) => "image",
        MessageBody::Audio(_) => "audio",
        MessageBody::Video(_) => "video",
        MessageBody::Deleted { .. } => "deleted",
        _ => "other",
    }
}

/// What a [`Driver::wait`] waits for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitFor {
    /// Any received chat message ([`Event::Message`]).
    Message,
    /// The connection reached [`ConnectionState::Connected`].
    Connected,
    /// This device joined the group ([`Event::JoinedGroup`]).
    Joined,
    /// The group's membership changed ([`Event::MembersChanged`]).
    Members,
    /// The chat list changed ([`Event::ChatsChanged`]).
    Chats,
    /// This device was removed ([`Event::Removed`]).
    Removed,
}

impl WaitFor {
    /// Parses the script token for a wait kind.
    pub fn parse(token: &str) -> Option<Self> {
        Some(match token {
            "message" | "msg" => WaitFor::Message,
            "connected" | "connect" => WaitFor::Connected,
            "joined" | "join" => WaitFor::Joined,
            "members" => WaitFor::Members,
            "chats" => WaitFor::Chats,
            "removed" => WaitFor::Removed,
            _ => return None,
        })
    }

    fn label(self) -> &'static str {
        match self {
            WaitFor::Message => "a message",
            WaitFor::Connected => "the connection",
            WaitFor::Joined => "joining the group",
            WaitFor::Members => "a membership change",
            WaitFor::Chats => "a chat-list change",
            WaitFor::Removed => "removal",
        }
    }

    fn matches(self, event: &Event) -> bool {
        match self {
            WaitFor::Message => matches!(event, Event::Message(_)),
            WaitFor::Connected => {
                matches!(event, Event::Connection(ConnectionState::Connected))
            }
            WaitFor::Joined => matches!(event, Event::JoinedGroup),
            WaitFor::Members => matches!(event, Event::MembersChanged { .. }),
            WaitFor::Chats => matches!(event, Event::ChatsChanged),
            WaitFor::Removed => matches!(event, Event::Removed),
        }
    }
}

#[derive(Default)]
struct Log {
    events: Mutex<Vec<Event>>,
    changed: Notify,
}

/// Parses `<username>@<server_id>`.
pub fn parse_user(text: &str) -> Result<UserId, DriverError> {
    UserId::parse(text)
        .filter(|u| !u.username.is_empty() && !u.server_id.is_empty())
        .ok_or_else(|| DriverError::BadUserId(text.to_owned()))
}

/// How long a `wait` blocks by default.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

/// Resolves an invite read from a file to the raw `InvitePayload` bytes
/// [`client::Client::register`] expects, accepting either form: the base64url
/// **text** an admin shares / the server logs, or the raw payload bytes the bot
/// writes. Tries text first (the human-shareable form); falls back to raw.
pub fn resolve_invite(raw: Vec<u8>) -> Vec<u8> {
    if let Ok(text) = std::str::from_utf8(&raw)
        && let Ok(bytes) = client::identity::payload::from_text(text)
        && client::identity::Invite::decode(&bytes).is_ok()
    {
        return bytes;
    }
    raw
}

/// A single bot device: a [`client::Client`] and its drained event log.
pub struct Driver {
    client: Client,
    log: Arc<Log>,
    /// Events already matched by a `wait`, so the next `wait` starts after them.
    seen: usize,
    /// The text of the most recent message a `wait` matched, for `expect`.
    last_message: Option<Message>,
    /// The default `wait` timeout.
    timeout: Duration,
}

impl std::fmt::Debug for Driver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Driver").finish_non_exhaustive()
    }
}

impl Driver {
    /// Opens a device with `config` (the caller chooses the data directory, key
    /// store and clock) and begins draining its event stream. The key store is
    /// the core's — keys never leave it.
    pub async fn open(config: ClientConfig) -> Result<Self, DriverError> {
        let mut client = Client::open(config).await?;
        // A freshly opened client always has its one event stream.
        let mut events = client
            .take_events()
            .expect("a freshly opened client has its event stream");
        let log = Arc::new(Log::default());
        let sink = Arc::clone(&log);
        tokio::spawn(async move {
            while let Some(event) = events.next().await {
                // The lock is poisoned only if a holder panicked; recover the
                // guard and carry on so the drain never wedges.
                sink.events
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .push(event);
                sink.changed.notify_waiters();
            }
        });
        Ok(Self {
            client,
            log,
            seen: 0,
            last_message: None,
            timeout: DEFAULT_TIMEOUT,
        })
    }

    /// Sets the default `wait` timeout.
    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    /// The underlying core handle, for a call the driver does not wrap.
    pub fn client(&self) -> &Client {
        &self.client
    }

    // --- Signup and linking ---

    /// Registers this device from an invite payload.
    pub async fn register(&self, invite: &[u8]) -> Result<UserId, DriverError> {
        Ok(self.client.register(invite).await?)
    }

    /// The link request to show the identity device.
    pub async fn link_request(&self) -> Result<Vec<u8>, DriverError> {
        Ok(self.client.link_request().await?)
    }

    /// Identity device: approves a link request, returning the approval.
    pub async fn approve_link(&self, request: &[u8]) -> Result<Vec<u8>, DriverError> {
        Ok(self.client.approve_link(request).await?)
    }

    /// New device: completes linking with the approval.
    pub async fn complete_link(&self, approval: &[u8]) -> Result<UserId, DriverError> {
        Ok(self.client.complete_link(approval).await?)
    }

    // --- Running ---

    /// Starts the engine (connects and keeps the device in the group).
    pub async fn start(&self) -> Result<(), DriverError> {
        Ok(self.client.start().await?)
    }

    /// Stops the engine.
    pub fn stop(&self) {
        self.client.stop();
    }

    /// Whether there is an authenticated connection right now.
    pub fn is_connected(&self) -> bool {
        self.client.is_connected()
    }

    // --- Admin / membership ---

    /// Admin: creates the group with this device as its only member.
    pub async fn create_group(&self) -> Result<(), DriverError> {
        Ok(self.client.create_group().await?)
    }

    /// Admin: a new invite for `username`.
    pub async fn create_invite(&self, username: &str) -> Result<client::InviteInfo, DriverError> {
        Ok(self.client.create_invite(username).await?)
    }

    /// Admin: the unused invites.
    pub async fn list_invites(&self) -> Result<Vec<client::InviteInfo>, DriverError> {
        Ok(self.client.list_invites().await?)
    }

    /// Admin: adds all of `user`'s devices to the lobby.
    pub async fn add_user(&self, user: &UserId) -> Result<(), DriverError> {
        Ok(self.client.add_user(user).await?)
    }

    /// Admin: removes `user`.
    pub async fn remove_user(&self, user: &UserId) -> Result<(), DriverError> {
        Ok(self.client.remove_user(user).await?)
    }

    /// Admin: creates a named group with `members`, returning its chat id.
    pub async fn create_named_group(
        &self,
        name: Option<&str>,
        members: &[UserId],
    ) -> Result<ChatId, DriverError> {
        Ok(self.client.create_named_group(name, members).await?)
    }

    /// Admin: adds `user` to the named group `chat`.
    pub async fn add_to_group(&self, chat: ChatId, user: &UserId) -> Result<(), DriverError> {
        Ok(self.client.add_to_group(chat, user).await?)
    }

    /// Admin: removes `user` from the named group `chat`.
    pub async fn remove_from_group(&self, chat: ChatId, user: &UserId) -> Result<(), DriverError> {
        Ok(self.client.remove_from_group(chat, user).await?)
    }

    // --- Chats and messaging ---

    /// Opens (or gets) the DM with `user`, returning its chat id.
    pub async fn open_dm(&self, user: &UserId) -> Result<ChatId, DriverError> {
        Ok(self.client.open_dm(user).await?)
    }

    /// Sends text to `chat` (the lobby is [`ChatId::MAIN`]).
    pub fn send(&self, chat: ChatId, text: &str) -> Result<MessageId, DriverError> {
        Ok(self.client.send_message_in(chat, text, &[], None)?)
    }

    /// Sends an image (the file as a picker gives it) with an optional caption
    /// to `chat`. The core owns the image pipeline; the bot transforms nothing.
    pub async fn send_image(
        &self,
        chat: ChatId,
        picked: &[u8],
        caption: Option<&str>,
    ) -> Result<MessageId, DriverError> {
        Ok(self
            .client
            .send_image_in(chat, picked, caption, &[])
            .await?)
    }

    /// Downloads the decrypted bytes of the image message `id`.
    pub async fn download_image(&self, id: MessageId) -> Result<Vec<u8>, DriverError> {
        Ok(self.client.download_image(id).await?)
    }

    /// The last `limit` messages in `chat`, oldest first.
    pub fn history(&self, chat: ChatId, limit: usize) -> Result<Vec<Message>, DriverError> {
        Ok(self.client.history_in(chat, limit)?)
    }

    /// The chat list.
    pub fn chats(&self) -> Result<Vec<Chat>, DriverError> {
        Ok(self.client.chats()?)
    }

    /// The lobby's member devices.
    pub fn members(&self) -> Result<Vec<Member>, DriverError> {
        Ok(self.client.members()?)
    }

    /// A named group or DM's member devices.
    pub fn group_members(&self, chat: ChatId) -> Result<Vec<Member>, DriverError> {
        Ok(self.client.group_members(chat)?)
    }

    /// This device's user id, device id and whether it is the admin.
    pub fn whoami(&self) -> Result<(Option<UserId>, Option<DeviceId>, bool), DriverError> {
        let user = self.client.user_id()?;
        let device = self.client.device_id()?;
        let admin = user.is_some() && self.client.is_admin()?;
        Ok((user, device, admin))
    }

    // --- Events ---

    /// Blocks until an event matching `what` arrives (after those already
    /// matched by earlier `wait`s) or `timeout` elapses. A matched
    /// [`Event::Message`] is remembered for [`Driver::expect`].
    pub async fn wait(&mut self, what: WaitFor, timeout: Duration) -> Result<Event, DriverError> {
        self.scan(timeout, what.label(), |e| what.matches(e)).await
    }

    /// Blocks for the default timeout.
    pub async fn wait_default(&mut self, what: WaitFor) -> Result<Event, DriverError> {
        let timeout = self.timeout;
        self.wait(what, timeout).await
    }

    /// Blocks until a received [`Event::Message`] whose text contains
    /// `substring` arrives, returning it (and remembering it for `expect`).
    /// Non-matching events in between are skipped without consuming the match.
    pub async fn wait_message(
        &mut self,
        substring: &str,
        timeout: Duration,
    ) -> Result<Message, DriverError> {
        let wanted = substring.to_owned();
        let label = format!("a message containing {substring:?}");
        let event = self
            .scan(
                timeout,
                &label,
                |e| matches!(e, Event::Message(m) if text_of(m).contains(&wanted)),
            )
            .await?;
        match event {
            Event::Message(message) => Ok(message),
            _ => unreachable!("scan matched only Event::Message"),
        }
    }

    /// The shared scan: from the cursor, return the first logged event for
    /// which `pred` holds (advancing the cursor past it), or time out.
    async fn scan(
        &mut self,
        timeout: Duration,
        label: &str,
        pred: impl Fn(&Event) -> bool,
    ) -> Result<Event, DriverError> {
        let deadline = tokio::time::Instant::now() + timeout;
        loop {
            let notified = self.log.changed.notified();
            {
                let events = self
                    .log
                    .events
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if let Some(offset) = events[self.seen..].iter().position(&pred) {
                    let index = self.seen + offset;
                    self.seen = index + 1;
                    let event = events[index].clone();
                    if let Event::Message(message) = &event {
                        self.last_message = Some(message.clone());
                    }
                    return Ok(event);
                }
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Err(DriverError::Timeout(timeout, label.to_owned()));
            }
        }
    }

    /// Asserts the most recently waited message's text contains `substring`.
    pub fn expect(&self, substring: &str) -> Result<(), DriverError> {
        let message = self.last_message.as_ref().ok_or(DriverError::NoMessage)?;
        let got = text_of(message);
        if got.contains(substring) {
            Ok(())
        } else {
            Err(DriverError::Expect {
                wanted: substring.to_owned(),
                got,
            })
        }
    }

    /// The text of the most recently waited message, if any.
    pub fn last_message_text(&self) -> Option<String> {
        self.last_message.as_ref().map(text_of)
    }

    /// The most recently waited message, if any.
    pub fn last_message(&self) -> Option<&Message> {
        self.last_message.as_ref()
    }
}
