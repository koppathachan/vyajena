//! The plain types a UI sees: events, messages, ids (client-core design D2).
//!
//! No OpenMLS or protobuf type appears here, so `flutter_rust_bridge` can wrap
//! them unchanged. The enums are `#[non_exhaustive]`: later task groups add
//! variants as they implement the features behind them.

use std::fmt;
use std::time::SystemTime;

use tokio::sync::mpsc;

/// A device id: the first 16 bytes of SHA-256 over the device auth key
/// (device-identity: User identity key and device certificates).
pub type DeviceId = [u8; protocol::device_identity::DEVICE_ID_LEN];

/// A user id `<username>@<server_id>` (device-identity: Federation-ready
/// identifiers).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct UserId {
    /// The local part, chosen by the admin.
    pub username: String,
    /// The server's server id.
    pub server_id: String,
}

impl UserId {
    /// `<username>@<server_id>`.
    pub fn new(username: impl Into<String>, server_id: impl Into<String>) -> Self {
        Self {
            username: username.into(),
            server_id: server_id.into(),
        }
    }

    /// The inverse of [`Display`](fmt::Display): parses `<username>@<server_id>`,
    /// splitting at the first `@`. `None` when there is no `@` (device-identity:
    /// Federation-ready identifiers). Either half may be empty, matching the
    /// callers this replaces; it is not a validity check.
    pub fn parse(text: &str) -> Option<Self> {
        let (username, server_id) = text.split_once('@')?;
        Some(Self::new(username, server_id))
    }

    pub(crate) fn to_pb(&self) -> crate::pb::UserId {
        crate::pb::UserId {
            username: self.username.clone(),
            server_id: self.server_id.clone(),
        }
    }

    pub(crate) fn from_pb(user: &crate::pb::UserId) -> Self {
        Self::new(user.username.clone(), user.server_id.clone())
    }
}

impl fmt::Display for UserId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}", self.username, self.server_id)
    }
}

/// A message's id in the local store: stable for the life of the database and
/// the handle a UI uses for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct MessageId(pub i64);

/// Where an own message stands (client-runtime: Send status).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SendStatus {
    /// Stored locally; the server has not accepted it yet.
    Sending,
    /// The server accepted it, which means it is durable there.
    Accepted,
    /// The server rejected it for a reason other than a stale epoch.
    Failed {
        /// Why, for display.
        reason: String,
    },
    /// Held behind the group's epoch while this device is wedged out of epoch
    /// sync and cannot self-recover (group-membership: Orphaned device
    /// self-recovery). Its text is kept, with its `msg_id`, to send once the
    /// device re-syncs: a distinct recoverable state, not a silent `Sending`
    /// and not `Failed`.
    OutOfSync,
}

/// Where an image or voice message's media is on this device (client-runtime: Image
/// download and cache; Expired media).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaState {
    /// Not downloaded: the blur shows, and a tap downloads it.
    NotDownloaded,
    /// In this device's media cache: it opens at once.
    Available,
    /// The server no longer has it ("media expired").
    Expired,
}

/// An image message, as the UI sees it (message-content: Image messages). The
/// blob key is not here: it never leaves the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageBody {
    /// The blob's id, which names the image to [`crate::Client::download_image`]
    /// callers and keys the cache.
    pub blob_id: [u8; protocol::blob_store::BLOB_ID_LEN],
    /// Pixel width of the picture.
    pub width: u32,
    /// Pixel height of the picture.
    pub height: u32,
    /// The ThumbHash blur shown until the picture is downloaded.
    pub thumbhash: Vec<u8>,
    /// The blob's size on the server, in bytes.
    pub size: u64,
    /// The caption, if there is one. Its mentions are the message's
    /// [`Message::mentions`].
    pub caption: Option<String>,
    /// Where the picture is.
    pub state: MediaState,
    /// Set when the message is a polaroid card (message-content: Image cards).
    pub card: Option<CardBody>,
}

/// What makes a picture a polaroid card, as the UI sees it (polaroid-cards: A
/// card flips and opens its link).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardBody {
    /// The `https://` URL its button opens.
    pub link: Option<CardLink>,
    /// The writing on its back.
    pub note: Option<String>,
    /// Its tilt in thousandths of a degree, positive clockwise; the same on
    /// every device.
    pub tilt_millidegrees: i32,
}

/// A card's link, checked by [`protocol::cards::card_link_host`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLink {
    /// The URL to open.
    pub url: String,
    /// The host it opens, to show on the card.
    pub host: String,
    /// Whether the host is a music or video site.
    pub plays: bool,
}

impl CardLink {
    /// The link of a card for `url`, or `None` when a card may not carry it.
    /// Contacts nothing.
    pub fn from_url(url: &str) -> Option<Self> {
        let host = protocol::cards::card_link_host(url)?;
        Some(Self {
            url: url.to_owned(),
            host: host.to_owned(),
            plays: protocol::cards::is_player_site(host),
        })
    }
}

/// A voice message, as the UI sees it (message-content: Audio messages). The blob
/// key is not here: it never leaves the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioBody {
    /// The blob's id, which keys the cache.
    pub blob_id: [u8; protocol::blob_store::BLOB_ID_LEN],
    /// The clip's length in milliseconds.
    pub duration_ms: u32,
    /// The amplitude peaks, one byte each (255 the loudest), drawn as bars before
    /// the clip is downloaded.
    pub waveform: Vec<u8>,
    /// The blob's size on the server, in bytes.
    pub size: u64,
    /// Where the clip is.
    pub state: MediaState,
}

/// A video message, as the UI sees it (message-content: Video messages). The
/// blob key is not here: it never leaves the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoBody {
    /// The blob's id, which names the clip to [`crate::Client::download_video`]
    /// callers and keys the cache.
    pub blob_id: [u8; protocol::blob_store::BLOB_ID_LEN],
    /// Pixel width of the clip, for the bubble's aspect ratio.
    pub width: u32,
    /// Pixel height of the clip, for the bubble's aspect ratio.
    pub height: u32,
    /// The clip's length in milliseconds.
    pub duration_ms: u32,
    /// The first-frame ThumbHash blur shown until the clip is downloaded.
    pub thumbhash: Vec<u8>,
    /// The blob's size on the server, in bytes.
    pub size: u64,
    /// The caption, if there is one (message-content: Video caption and
    /// mentions). Its mentions are the message's [`Message::mentions`].
    pub caption: Option<String>,
    /// Where the clip is.
    pub state: MediaState,
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum MessageBody {
    /// A text message (message-content: Text only).
    Text(String),
    /// An image with an optional caption (message-content: Image messages).
    /// Boxed: a picture's description is large next to a text, and `Message`
    /// is carried in every event.
    Image(Box<ImageBody>),
    /// A voice message (message-content: Audio messages). Boxed like an image.
    Audio(Box<AudioBody>),
    /// A short video message (message-content: Video messages). Boxed like an
    /// image.
    Video(Box<VideoBody>),
    /// A deleted message, shown as a tombstone "This message was deleted"
    /// (message-deletion: Tombstone, not erasure). A delete is final: the
    /// plaintext is dropped everywhere, DMs included, so there is nothing to
    /// reveal.
    Deleted {
        /// An admin deleted another user's message in the lobby or a named
        /// group, so the tombstone reads "by the admin".
        by_admin: bool,
    },
    /// A La Pipopipette game, shown as a board card that the chat view fills
    /// from the game store and updates as moves stream in (change
    /// `la-pipopipette`). The anchor is the `GameStart` message; join, move and
    /// resign events update the same card rather than adding tiles.
    Game {
        /// The 16-byte game id, the handle the UI reads the board with.
        game_id: [u8; 16],
        /// This is the game's result card: the event that finished it, shown
        /// where the game ended (la-pipopipette: A finished game re-posts its
        /// result card). `false` for the `GameStart` anchor.
        result: bool,
        /// Which game it is (vyrds-games: A Vyrds game shows like any game and
        /// opens its own board).
        kind: crate::games::GameKind,
    },
    /// A body this version does not know: shown as "needs a newer app
    /// version" (message-content: Inner content format).
    Unsupported,
}

/// Who a mention points at (message-content: Mentions).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MentionTarget {
    /// One user.
    User(UserId),
    /// Every member; any member may send it.
    Everyone,
    /// The channel with this id; it mentions no user.
    Channel([u8; 16]),
}

/// One mention in a text: its target and the UTF-8 byte range of the text
/// it covers (message-content: Mentions).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Mention {
    /// Who it points at.
    pub target: MentionTarget,
    /// UTF-8 byte offset of the range in the text.
    pub start: usize,
    /// UTF-8 byte length of the range.
    pub len: usize,
}

impl Mention {
    /// Whether it names `user` or everyone.
    pub fn names(&self, user: &UserId) -> bool {
        match &self.target {
            MentionTarget::User(target) => target == user,
            MentionTarget::Everyone => true,
            MentionTarget::Channel(_) => false,
        }
    }
}

/// What a reply's original message was, so the UI renders the right quote
/// preview even when this device does not hold the original (message-content:
/// Reply quote describes the original's kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyOriginalKind {
    /// A text message: show the quoted text.
    Text,
    /// A picture: show a picture preview (its caption is the quote, if any).
    Image,
    /// A voice message: show a mic glyph and the duration.
    Audio,
    /// A video message: show a video glyph and "Video" (change `video-messages`).
    Video,
}

/// What a reply answers (message-content: Replies; Reply quote describes the
/// original's kind; client-runtime: Reply lookup).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reply {
    /// The user who sent the original.
    pub to: UserId,
    /// The quote of the original the replier's core sent (empty for a voice
    /// original; `kind` then says what to render).
    pub quote: String,
    /// What the original was, for the preview.
    pub kind: ReplyOriginalKind,
    /// For a voice original, its length in milliseconds (0 otherwise).
    pub duration_ms: u32,
    /// For a picture original, its ThumbHash (empty otherwise), so the preview
    /// shows a thumbnail without holding the original.
    pub thumbhash: Vec<u8>,
    /// The original's local id, when this device has it stored.
    pub original: Option<MessageId>,
    /// The original was deleted and this device holds the delete, so the quote
    /// shows "deleted message" in place of the stored snapshot (message-deletion:
    /// Deleting media and replies).
    pub original_deleted: bool,
}

/// A chat: the lobby, a named group or a DM. The lobby is
/// [`ChatId::MAIN`]; the other ids are local to this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChatId(pub i64);

impl ChatId {
    /// The main group.
    pub const MAIN: ChatId = ChatId(0);

    /// Whether this is the main group.
    pub fn is_main(self) -> bool {
        self == Self::MAIN
    }
}

/// What a chat is (app-ui: Chat list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatKind {
    /// The system lobby: the one all-members group (multi-group: The system
    /// lobby). Shown as the fixed name "lobby".
    Lobby,
    /// An admin-created named group (multi-group).
    Group {
        /// The name the admin set; `None` until then (the UI shows a
        /// placeholder).
        name: Option<String>,
        /// The server closed it. History only.
        closed: bool,
    },
    /// A channel the user joined (channels: Joined channels in the chat list).
    /// Shown as `#name`.
    Channel {
        /// Its name without `#`; `None` until the admin's directory names it.
        name: Option<String>,
        /// The admin archived it. History only.
        archived: bool,
    },
    /// A DM with `peer` (direct-messages).
    Dm {
        /// The other user.
        peer: UserId,
        /// None of the peer's devices can read it now, because none was added
        /// yet or all are paused ([`crate::Client::away_members`]): messages wait
        /// to be sent ("Waiting for Bobby's devices").
        waiting: bool,
        /// The server closed it: the peer was removed. History only.
        closed: bool,
    },
}

/// One chat in the chat list (app-ui: Chat list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chat {
    /// Its id.
    pub id: ChatId,
    /// Main group or DM.
    pub kind: ChatKind,
    /// Received messages after the read mark that show as new content (no game
    /// event, delete tombstone or deleted message), plus one per game that
    /// changed since the read mark and waits on this user's move or join
    /// (local-notifications: One unread rule).
    pub unread: u32,
    /// Mentions of this user not seen yet.
    pub unseen_mentions: u32,
    /// When its newest chat message was stored.
    pub last_message_at: Option<SystemTime>,
    /// This conversation is in the user's mute set (notification-prefs: Mute a
    /// conversation). Per-conversation only: it does not reflect whole-app mute,
    /// which [`MutePrefs::muted_all`] carries and the UI shows globally.
    pub muted: bool,
    /// This device joined the conversation's group with no earlier history and
    /// no backfill has arrived yet (device-history-sync: A joining device makes
    /// missing history clear): the app shows the floor notice.
    pub history_floor: bool,
}

impl Chat {
    /// Whether this chat's unread count counts toward any total (the DM total,
    /// the notification summary, the app badge): not muted and not closed
    /// (local-notifications: One unread rule).
    pub fn counts_in_total(&self) -> bool {
        !self.muted
            && !matches!(
                self.kind,
                ChatKind::Group { closed: true, .. }
                    | ChatKind::Dm { closed: true, .. }
                    | ChatKind::Channel { archived: true, .. }
            )
    }
}

/// One channel in the Channels list (channels: Browse and read without
/// joining).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Channel {
    /// Its chat; readable whether joined or not.
    pub id: ChatId,
    /// Its id, the same on every device, which a mention names.
    pub channel_id: [u8; 16],
    /// Its name without `#`.
    pub name: String,
    /// The user joined it.
    pub joined: bool,
    /// The admin archived it (shown only while joined).
    pub archived: bool,
    /// Unread messages; always 0 for a channel not joined (channels: Unjoined
    /// channels never count).
    pub unread: u32,
    /// When its newest chat message was stored.
    pub last_message_at: Option<SystemTime>,
}

/// The user's notification mute preferences, as the UI sees them
/// (notification-prefs, change `mute-notifications`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MutePrefs {
    /// The chats the user has muted individually.
    pub muted_chats: Vec<ChatId>,
    /// Whole-app mute: every conversation is silenced, overriding the per-chat
    /// set (notification-prefs: Mute the whole app).
    pub muted_all: bool,
}

/// What a mute/unmute targets (notification-prefs: Mute a conversation; Mute the
/// whole app).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MuteTarget {
    /// One conversation.
    Conversation(ChatId),
    /// Every conversation at once (the `muted_all` flag).
    Global,
}

/// What a user reports to the admin (moderation: Report a message; Report a
/// user, change `report-and-block`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportTarget {
    /// A specific message, by its local id. The core decides whether to send a
    /// group/lobby reference or a DM quote by the message's chat.
    Message(MessageId),
    /// A whole user, by their id, with no message reference or quote.
    User(UserId),
}

/// A chat message, received or sent by this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// Local id.
    pub id: MessageId,
    /// The chat it is in.
    pub chat: ChatId,
    /// The sending user.
    pub sender: UserId,
    /// The sending device.
    pub sender_device: DeviceId,
    /// Whether this device sent it.
    pub outgoing: bool,
    /// Whether this device's user sent it, from this or another of their
    /// devices (qa-fixes D1: shown as an own message, with no sender label).
    pub own_user: bool,
    /// The body.
    pub body: MessageBody,
    /// The valid mentions in a text body, in text order (message-content:
    /// Mentions); empty for other bodies.
    pub mentions: Vec<Mention>,
    /// Whether a mention names this device's user or everyone, and another
    /// user sent it.
    pub mentions_me: bool,
    /// What it answers, if it is a reply (message-content: Replies). Boxed so a
    /// reply's quote payload (text, or a voice duration / picture ThumbHash)
    /// does not bloat every `Message`, which rides in each `Event`/`Received`
    /// (clippy `large_enum_variant`).
    pub reply: Option<Box<Reply>>,
    /// The sender's clock when it was sent.
    pub sent_at: Option<SystemTime>,
    /// When the server accepted it; `None` while sending.
    pub accepted_at: Option<SystemTime>,
    /// For own messages, where it stands; `None` for received ones.
    pub status: Option<SendStatus>,
    /// The reactions to it, oldest reactor first (pet-reactions: One reaction
    /// per person). Filled in the history and `Client::message`; empty in an
    /// [`Event::Message`], and always for a game card and a deleted message.
    pub reactions: Vec<Reaction>,
}

/// One user's reaction to a message (pet-reactions: The reactor's own pet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reaction {
    /// Who reacted.
    pub user: UserId,
    /// Whether that is this device's user.
    pub own: bool,
    /// The pose they picked.
    pub pose: crate::pet::ReactionPose,
    /// The species of their own pet, from their stored profile; `None` while
    /// it is not known.
    pub species: Option<crate::pet::PetSpecies>,
}

/// The connection to the server, as the UI shows it (client-runtime: Connection
/// lifecycle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConnectionState {
    /// Connecting or reconnecting with backoff.
    Connecting,
    /// Authenticated, with the `Connect` stream open.
    Connected,
    /// Not connected; the core will retry.
    Disconnected,
}

/// One event, delivered in order on the [`EventStream`] (client-runtime:
/// Events in order).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Event {
    /// A message was received and stored.
    Message(Message),
    /// An own message changed status.
    SendStatus {
        /// The message.
        id: MessageId,
        /// Its new status.
        status: SendStatus,
    },
    /// A user's stored profile changed (message-content: User-owned
    /// profiles): a `Profile` with a new value, or the profile dropped after
    /// [`Event::IdentityKeyChanged`] (both fields `None`). A `Profile` equal to
    /// the stored one (a re-send after an add) emits nothing.
    ProfileChanged {
        /// The user whose device sent it.
        user: UserId,
        /// The display name, if set.
        display_name: Option<String>,
        /// The "about" text, if set.
        about: Option<String>,
    },
    /// A message arrived that this device cannot read: it does not decrypt,
    /// or its MLS sender is not the device the server says sent it. Shown as a
    /// placeholder; nothing is dropped silently.
    Unreadable {
        /// Who the server says sent it.
        sender: Option<UserId>,
        /// When the server accepted it.
        accepted_at: Option<SystemTime>,
        /// The chat it was for.
        chat: ChatId,
    },
    /// Messages up to this time expired on the server before this device fetched
    /// them (message-delivery: Expiry and gap notice).
    Gap {
        /// `accepted_at` of the newest expired message.
        newest_expired_at: SystemTime,
        /// The chat they were for.
        chat: ChatId,
    },
    /// The reactions in a chat changed (pet-reactions: React with a pet pose):
    /// the app re-reads its history.
    ReactionsChanged {
        /// The chat.
        chat: ChatId,
    },
    /// The chat list changed (change `dms`): a DM was opened or joined, the
    /// peer's first device was added, or the server closed one.
    ChatsChanged,
    /// The user viewed a conversation up to its newest message
    /// (`Client::mark_chat_read`), or another of the user's devices read it and
    /// this device's read mark followed (read-state-sync: Read state converges
    /// across a user's devices). The app clears that conversation's posted
    /// notifications on this, the same way a notification tap does
    /// (local-notifications: Reading a conversation clears its notifications).
    ChatRead {
        /// The conversation that was read.
        chat: ChatId,
    },
    /// This device was removed for inactivity; messages since `missed_since`
    /// were not kept for it (group-membership: Automatic re-add).
    RemovedForInactivity {
        /// Start of the missed period.
        missed_since: SystemTime,
    },
    /// This device was re-added to the group after a removal.
    Rejoined,
    /// People joined a named group while this device was paused or behind; it
    /// learned of them when it came back (self-rejoin: A device returns without
    /// help). In the lobby each comes as a [`Event::MembersChanged`] whose `by` is
    /// that person, since who added them is unknown.
    PeopleJoined {
        /// The group's chat.
        chat: ChatId,
        /// Who joined.
        users: Vec<UserId>,
    },
    /// A device asks to be back in a group, and this user has to agree
    /// (group-membership: Approved devices return without a person): this
    /// device's copy of the group holds neither its leaf nor an entry it may
    /// return with by itself. Told once per question; the question stays in
    /// [`crate::Client::readd_questions`] until
    /// [`crate::Client::confirm_readd`] or [`crate::Client::dismiss_readd`]
    /// answers it, or the group does. Nothing is added meanwhile.
    ReaddPrompt {
        /// The chat the device would be re-added to.
        chat: ChatId,
        /// The user whose device it is.
        user: UserId,
        /// The device to re-add.
        device: DeviceId,
    },
    /// Some of [`crate::Client::readd_questions`] settled themselves: the device
    /// is back, was removed, or its chat was closed.
    ReaddQuestionsChanged,
    /// invite-proof: People without a valid proof wait for the admin.
    /// [`crate::Client::waiting_people`] changed.
    WaitingPeopleChanged,
    /// invite-proof: An invite is used for one key. Somebody came in with an
    /// invite this device saw revoked, or used for another identity key.
    InviteMisused {
        /// The person who came in.
        user: UserId,
    },
    /// admin-recovery: Admin re-key forces peer re-trust. A lobby of the admin
    /// `user`, whose identity key changed, waits for this user to compare safety
    /// numbers ([`crate::Client::held_admin`]).
    LobbyHeld {
        /// The admin.
        user: UserId,
    },
    /// invite-proof: The joiner checks who lets it in. The server offered a
    /// lobby that nobody the owner vouches for signed. This device did not join
    /// it.
    FalseLobby,
    /// read-state-sync: Device names stay between a user's own devices. A name in
    /// [`crate::Client::device_names`] changed.
    DeviceNamesChanged,
    /// device-pause: Quiet devices list. [`crate::Client::quiet_devices`]
    /// changed, on a server admin's device.
    QuietDevicesChanged,
    /// group-roster: Reconciler surfaces drift (change `roster-of-record`). The
    /// server reported a non-revoked device in the group's tree whose user is not
    /// a current member of the roster of record — an admin device (lobby or named
    /// group) is prompted to remove it. Advisory only: nothing changes until the
    /// admin acts (e.g. [`crate::Client::remove_from_group`]).
    RemovePrompt {
        /// The chat the extra device is in.
        chat: ChatId,
        /// The user whose device it is.
        user: UserId,
        /// The extra device.
        device: DeviceId,
    },
    /// A chat is out of sync: this device is wedged behind the group's epoch
    /// and cannot self-recover (no device able to re-add it is online, or the
    /// re-add daily limit is reached), so the app shows an "out of sync —
    /// re-sync" affordance rather than leaving a held send a silent hourglass
    /// (group-membership: Orphaned device self-recovery; app-ui: Out-of-sync
    /// re-sync affordance). Cleared when the device re-syncs ([`Event::Rejoined`]
    /// / [`Event::JoinedGroup`]).
    OutOfSync {
        /// The chat that is out of sync.
        chat: ChatId,
    },
    /// A known user's identity key changed; adding their devices is blocked
    /// until the user accepts the new key (key-directory: Clients verify the
    /// identity chain).
    IdentityKeyChanged {
        /// The user.
        user: UserId,
    },
    /// The server presented a TLS key that does not match the pin (client-runtime:
    /// Connection lifecycle). The core stops connecting until
    /// [`crate::Client::start`] is called again.
    ServerIdentityError,
    /// The server refused this app as older than its minimum (wire-transport:
    /// Minimum app version is enforced; app-ui: Update nudge). The core stops
    /// connecting until [`crate::Client::start`] is called again.
    UpdateRequired {
        /// The server's minimum app version.
        min_app_version: String,
    },
    /// The server answered `Authenticate` or the stream with `PERMISSION_DENIED`:
    /// this device was revoked (removed from the group by the admin, or by
    /// another device of its user). Emitted once; the core stops connecting
    /// and local history stays readable (client-runtime: Connection
    /// lifecycle).
    Removed,
    /// This device joined the group from a Welcome for the first time.
    JoinedGroup,
    /// The group's member devices changed (a commit was merged, or this
    /// device joined or created the group, with empty lists).
    MembersChanged {
        /// Devices the commit added.
        added: Vec<Member>,
        /// Devices the commit removed.
        removed: Vec<Member>,
        /// The committer's user; `None` when this device joined from a
        /// Welcome.
        by: Option<UserId>,
        /// The devices in `added` or `removed` that changed automatically:
        /// removed by the server's inactivity Remove, or re-added after one (the
        /// same device id). The UI shows no notice for them (qa-fixes D5).
        automatic: Vec<Member>,
    },
    /// This device refused a commit or Welcome the server delivered: a leaf's
    /// certificate, its key or the commit-authority rule did not check out
    /// (group-membership: Device-level membership; Commit authority). It
    /// cannot follow the group until it is re-added.
    CommitRefused {
        /// Why, for display.
        reason: String,
    },
    /// This device asked the server to be added again after it could not use a
    /// Welcome, or because it had no group at start (group-membership:
    /// Re-add after an unusable Welcome). Only `Asked` and `LimitReached`
    /// change what the device waits for.
    ReaddRequested {
        /// What the server answered.
        outcome: ReaddOutcome,
    },
    /// The connection state changed.
    Connection(ConnectionState),
    /// The user's mute set changed (notification-prefs: Mute preference sync):
    /// a `MutePrefs` snapshot was adopted from the server, or this device's own
    /// mute/unmute took effect. The UI re-reads [`crate::Client::mute_prefs`]
    /// and the chats' `muted` flags.
    MutePrefsChanged,
    /// A La Pipopipette game changed in a chat (change `la-pipopipette`): a
    /// start, join, move or resign was applied, so the chat view re-reads the
    /// board for `game_id` from the game store. The game events ride the normal
    /// message/stream path; this is the signal that the derived board moved.
    GameChanged {
        /// The chat the game is in.
        chat: ChatId,
        /// The game whose board changed.
        game_id: [u8; 16],
    },
    /// A manual presence flag changed (manual-presence: change `manual-presence`).
    /// `user` is `None` when this device's own flag changed (the user toggled it),
    /// and `Some(user)` when a `PresenceUpdate` for that peer was applied. The UI
    /// re-reads [`crate::Client::my_presence`] or [`crate::Client::presence_of`].
    PresenceChanged {
        /// The peer whose flag changed, or `None` for this user's own flag.
        user: Option<UserId>,
    },
    /// This admin device removed `user`, who turned games off, from the game
    /// group `chat` (no-games: Admin devices remove opted-out members from game
    /// groups). Local only: nothing about it goes into the group.
    GamesOffRemoved {
        /// The game group.
        chat: ChatId,
        /// The member who turned games off.
        user: UserId,
    },
}

/// A user's manual presence flag (manual-presence: Manual status, never
/// inferred). Exactly two values for the MVP; a peer whose flag is unknown is
/// represented by `None`, not a third value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// The user chose to appear online (shown green).
    Online,
    /// The user chose to appear offline (shown red).
    Offline,
}

impl Presence {
    /// From the shared protocol flag.
    pub(crate) fn from_protocol(p: protocol::presence::Presence) -> Self {
        match p {
            protocol::presence::Presence::Online => Presence::Online,
            protocol::presence::Presence::Offline => Presence::Offline,
        }
    }

    /// To the shared protocol flag.
    pub(crate) fn to_protocol(self) -> protocol::presence::Presence {
        match self {
            Presence::Online => protocol::presence::Presence::Online,
            Presence::Offline => protocol::presence::Presence::Offline,
        }
    }
}

/// The server's answer to `Keys.RequestReadd` (group-membership: Re-add after an
/// unusable Welcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaddOutcome {
    /// The server will have this device re-added; it waits for the new Welcome.
    Asked,
    /// It is not in the group yet: it waits for its first add as usual.
    NotAMember,
    /// A Welcome for it is still on its way.
    WelcomeQueued,
    /// It already waits to be re-added.
    AlreadyWaiting,
    /// It asked too often today; it asks again at a later start.
    LimitReached,
}

/// A user's profile (message-content: User-owned profiles).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Profile {
    /// The display name, if set.
    pub display_name: Option<String>,
    /// The "about" text, if set.
    pub about: Option<String>,
    /// The user's pet as other members see it, if they have one to show
    /// (change `activity-pet-visible-to-others`).
    pub pet: Option<MemberPet>,
}

/// A member's pet as others see it: species, name and a coarse band, never the
/// live animation (change `activity-pet-visible-to-others`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberPet {
    /// The species.
    pub species: crate::pet::PetSpecies,
    /// The name.
    pub name: String,
    /// The coarse band; `None` when the member does not share their pet's mood
    /// (change `pet-optin-sharing`).
    pub band: Option<crate::pet::PetBand>,
}

/// A device that waits for this user's agreement to be back in a chat
/// ([`crate::Client::readd_questions`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaddQuestion {
    /// The chat.
    pub chat: ChatId,
    /// The device's user.
    pub user: UserId,
    /// The device.
    pub device: DeviceId,
    /// Whether the user agreed already; it is added on the next connection.
    pub agreed: bool,
    /// When it asked.
    pub asked_at: SystemTime,
}

/// A group member device, as the UI lists it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Member {
    /// The device's user.
    pub user: UserId,
    /// The device.
    pub device: DeviceId,
}

/// Why a person waits for the admin instead of being let in (invite-proof:
/// People without a valid proof wait for the admin).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WaitingReason {
    /// They came without a proof of an invite: an older app, or an invite made
    /// before the lobby knew its inviters.
    NoProof,
    /// What they brought does not prove an invite.
    FalseProof,
    /// The invite ran out.
    Expired,
    /// The invite was revoked or replaced.
    Revoked,
    /// Somebody else already joined with this invite.
    UsedByAnother,
}

impl WaitingReason {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::NoProof => "no_proof",
            Self::FalseProof => "false_proof",
            Self::Expired => "expired",
            Self::Revoked => "revoked",
            Self::UsedByAnother => "used_by_another",
        }
    }

    pub(crate) fn parse(text: &str) -> Self {
        match text {
            "false_proof" => Self::FalseProof,
            "expired" => Self::Expired,
            "revoked" => Self::Revoked,
            "used_by_another" => Self::UsedByAnother,
            _ => Self::NoProof,
        }
    }
}

/// A person the admin decides about ([`crate::Client::waiting_people`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingPerson {
    /// The person.
    pub user: UserId,
    /// Why they wait.
    pub reason: WaitingReason,
    /// Since when.
    pub since: SystemTime,
}

/// A comparison of safety numbers that has begun
/// ([`crate::Client::begin_comparison`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// The groups of the other person's number to type, counted from 0 in
    /// reading order. `None`: too many wrong entries, only scanning is left.
    pub groups: Option<[usize; protocol::invite_proof::TYPED_GROUPS]>,
}

/// An invite the admin created (device-identity: Invites).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteInfo {
    /// The single-use code.
    pub code: String,
    /// The user id it creates.
    pub user: UserId,
    /// When it expires unless used.
    pub expires_at: SystemTime,
    /// The invite payload to show as a QR code or text: relay address, TLS
    /// pin, code and user id. Empty in [`crate::Client::list_invites`].
    pub payload: Vec<u8>,
}

/// Where a push token comes from (device-identity: Push token registration).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushPlatform {
    /// Firebase Cloud Messaging.
    Fcm,
    /// Apple Push Notification service.
    Apns,
}

/// A push token as the platform SDK hands it over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushToken {
    /// The platform.
    pub platform: PushPlatform,
    /// The token.
    pub token: String,
}

/// The one ordered event stream of a [`crate::Client`].
#[derive(Debug)]
pub struct EventStream {
    rx: mpsc::UnboundedReceiver<Event>,
}

impl EventStream {
    /// The next event, or `None` once the client is gone.
    pub async fn next(&mut self) -> Option<Event> {
        self.rx.recv().await
    }

    /// The next event if one is ready, without waiting.
    pub fn try_next(&mut self) -> Option<Event> {
        self.rx.try_recv().ok()
    }
}

/// The sending half, kept by the client.
#[derive(Debug, Clone)]
pub(crate) struct EventSender {
    tx: mpsc::UnboundedSender<Event>,
}

impl EventSender {
    /// Emits `event`. Emitting after the UI dropped the stream is not an
    /// error: there is nobody left to tell.
    pub(crate) fn emit(&self, event: Event) {
        let _ = self.tx.send(event);
    }
}

/// A connected sender and stream.
pub(crate) fn channel() -> (EventSender, EventStream) {
    let (tx, rx) = mpsc::unbounded_channel();
    (EventSender { tx }, EventStream { rx })
}
