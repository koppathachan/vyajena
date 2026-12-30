//! The plain types Dart holds (flutter-app design D2). Times are milliseconds
//! since the Unix epoch, device ids lowercase hex, message ids the core's
//! local ids.

use flutter_rust_bridge::frb;

/// A user id `<username>@<server_id>`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct UserRef {
    /// The local part, chosen by the admin.
    pub username: String,
    /// The server's server id.
    pub server_id: String,
}

/// service-accounts: Clients learn the account class with the identity key. A
/// user's class as this device pinned it; the app shows a referee only as
/// "Referee", with the referee mark, never by a profile display name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountClassView {
    /// An ordinary user, created by an admin's invite.
    User,
    /// The game referee, a service account.
    Referee,
    /// A class this version does not know: never listed, never a referee.
    Unknown,
}

/// admin-roles: Server-admins. The owner-admin and the users it promoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerAdminsInfo {
    /// The owner-admin.
    pub owner: UserRef,
    /// The promoted server-admins, sorted; never the owner.
    pub server_admins: Vec<UserRef>,
}

/// The app-version advisory the server advertises on `ServerInfo` (change
/// `update-nudge`; app-ui: Update nudge), as `Core::server_advisory` returns it.
/// Both are the operator-configured version strings, verbatim and empty when
/// none. The app compares its running version against these and shows a
/// dismissible banner (below `latest_app_version`) or a blocking screen (below
/// `min_app_version`); it opens only its own compiled-in store link, never a URL
/// from the server (no store URL rides on this type).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateAdvisory {
    /// The latest published app version, or empty when the operator set none.
    pub latest_app_version: String,
    /// The minimum app version the server still speaks to, or empty when none.
    pub min_app_version: String,
    /// The server's human-readable name from `ServerInfo`, or empty when the
    /// operator set none. The app shows it next to the server id, never in its
    /// place (app-shell: Profile tab).
    pub display_name: String,
}

/// Where an image or voice message's media is on this device (client-runtime: Image
/// download and cache; Expired media).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaStatus {
    /// Not downloaded: the blur shows and a tap downloads it.
    NotDownloaded,
    /// Cached on this device: it opens at once.
    Available,
    /// The server no longer has it: "media expired".
    Expired,
}

/// An image message (message-content: Image messages). No key and no blob id:
/// they stay in the core, which is given the message's local id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageView {
    /// Pixel width of the picture, to lay the bubble out before it loads.
    pub width: u32,
    /// Pixel height of the picture.
    pub height: u32,
    /// The ThumbHash blur to draw until the picture is downloaded.
    pub thumbhash: Vec<u8>,
    /// The picture's size on the server in bytes, to show before downloading.
    pub size: u64,
    /// The caption, only to be shown; its mentions are the message's
    /// `mentions`, as UTF-16 ranges of this text.
    pub caption: Option<String>,
    /// Where the picture is.
    pub state: MediaStatus,
    /// Set when the message is a polaroid card (message-content: Image cards).
    pub card: Option<CardView>,
}

/// What makes a picture a polaroid card (polaroid-cards: A card flips and opens
/// its link).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardView {
    /// What its button opens, if it has one.
    pub link: Option<CardLinkView>,
    /// The writing on its back.
    pub note: Option<String>,
    /// Its tilt in thousandths of a degree, positive clockwise; the same on
    /// every device.
    pub tilt_millidegrees: i32,
}

/// A card's link, checked by the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardLinkView {
    /// The `https://` URL to open outside the app.
    pub url: String,
    /// The host it opens, to show on the card.
    pub host: String,
    /// Whether the host is a music or video site (a play symbol).
    pub plays: bool,
}

/// What a link's page offers for a new card (polaroid-cards: The link fills in
/// the card).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDefaultsView {
    /// The page's title, short enough for a caption.
    pub caption: Option<String>,
    /// The page's picture as a WebP.
    pub picture: Option<Vec<u8>>,
    /// The link as the posted card shows it, also when the page gave nothing.
    pub link: Option<CardLinkView>,
}

/// A picture as a file for the phone's gallery (client-runtime: Gallery copy of
/// a picture).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryImageView {
    /// The file's bytes.
    pub bytes: Vec<u8>,
    /// Whether it is a PNG, which keeps transparency; else it is a JPEG.
    pub png: bool,
}

/// Which on-device engine produced a subject cutout (photo-sticker:
/// Segmentation seam and RGBA contract). The app passes the source its platform
/// plugin used; the core encodes every source identically, so this only names
/// the producer. Only the two MVP sources are exposed; `Server`/`OnnxLocal` are
/// reserved in the core for later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StickerSource {
    /// iOS Vision foreground/subject mask.
    IosVision,
    /// Android ML Kit Subject Segmentation.
    AndroidMlKit,
}

impl StickerSource {
    pub(crate) fn to_core(self) -> client::media::SegmentationSource {
        match self {
            Self::IosVision => client::media::SegmentationSource::IosVision,
            Self::AndroidMlKit => client::media::SegmentationSource::AndroidMlKit,
        }
    }
}

/// Text to draw into a sticker (photo-sticker: Text drawn into a sticker). The app
/// lays it out; the core draws it over the picture.
pub struct StickerText {
    /// Straight-alpha RGBA of the square that holds the whole sticker.
    pub rgba: Vec<u8>,
    /// The side of that square, in pixels.
    pub edge: u32,
    /// The text itself, for reading aloud.
    pub words: String,
}

impl StickerText {
    pub(crate) fn into_core(self) -> client::media::TextLayer {
        client::media::TextLayer {
            edge: self.edge,
            pixels: self.rgba,
            words: self.words,
        }
    }
}

/// One saved sticker as the library lists it (sticker-library: Saved sticker
/// library). The WebP bytes stay in the core; the app fetches them by id with
/// [`crate::api::core::Core::saved_sticker_image`] and shows a thumbhash
/// placeholder meanwhile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedStickerView {
    /// The library id, stable across sends.
    pub id: i64,
    /// Pixel width of the saved sticker.
    pub width: u32,
    /// Pixel height of the saved sticker.
    pub height: u32,
    /// The ThumbHash for a blurred placeholder.
    pub thumbhash: Vec<u8>,
    /// When it was added, Unix milliseconds.
    pub added_at_ms: i64,
}

/// A voice message (message-content: Audio messages). No key and no blob id: they
/// stay in the core, which is given the message's local id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioView {
    /// The clip's length in milliseconds.
    pub duration_ms: u32,
    /// The amplitude peaks, one byte each (255 the loudest), drawn as bars
    /// before the clip is downloaded.
    pub waveform: Vec<u8>,
    /// The clip's size on the server in bytes.
    pub size: u64,
    /// Where the clip is.
    pub state: MediaStatus,
}

/// A video message (message-content: Video messages). No key and no blob id: they
/// stay in the core, which is given the message's local id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoView {
    /// Pixel width of the clip, for the bubble's aspect ratio.
    pub width: u32,
    /// Pixel height of the clip, for the bubble's aspect ratio.
    pub height: u32,
    /// The clip's length in milliseconds.
    pub duration_ms: u32,
    /// The first-frame ThumbHash blur to draw until the clip is downloaded.
    pub thumbhash: Vec<u8>,
    /// The clip's size on the server in bytes, to show before downloading.
    pub size: u64,
    /// The caption, only to be shown; its mentions are the message's
    /// `mentions`, as UTF-16 ranges of this text (message-content: Video caption
    /// and mentions).
    pub caption: Option<String>,
    /// Where the clip is.
    pub state: MediaStatus,
}

/// What a message says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatBody {
    /// A text message.
    Text {
        /// The text, only to be shown.
        text: String,
    },
    /// An image with an optional caption.
    Image {
        /// The image. Boxed: it is large next to a text, and a message is
        /// carried in every event.
        image: Box<ImageView>,
    },
    /// A voice message.
    Audio {
        /// The clip. Boxed like an image: a message is carried in every event.
        audio: Box<AudioView>,
    },
    /// A video message.
    Video {
        /// The clip. Boxed like an image: a message is carried in every event.
        video: Box<VideoView>,
    },
    /// A deleted message, shown as a tombstone "This message was deleted"
    /// (message-deletion: Tombstone, not erasure). A delete is final: the
    /// plaintext is dropped everywhere, DMs included, so there is nothing to
    /// reveal.
    Deleted {
        /// An admin deleted another user's message in the lobby or a named
        /// group: the tombstone reads "by the admin".
        by_admin: bool,
    },
    /// A La Pipopipette game, shown as a board card the chat fills from the game
    /// store and updates as moves stream in (change `la-pipopipette`). The app
    /// reads the board with `game_state(chat_id, game_id)`.
    Game {
        /// The 16-byte game id.
        game_id: Vec<u8>,
        /// This is the game's result card, shown where the game ended; `false`
        /// for the `GameStart` anchor (la-pipopipette: A finished game re-posts
        /// its result card).
        result: bool,
        /// Which game it is (vyrds-games: A Vyrds game shows like any game
        /// and opens its own board).
        game: GameName,
    },
    /// A body this version does not know: shown as a placeholder saying the
    /// app needs an update (app-ui: Chat screen).
    Unsupported,
}

/// la-pipopipette: an edge of the dots grid as the app draws it (change
/// `la-pipopipette`).
pub struct GameEdgeView {
    /// Horizontal or vertical.
    pub orientation: GameOrientation,
    /// The dot row of the top/left endpoint.
    pub row: u32,
    /// The dot column of the top/left endpoint.
    pub col: u32,
}

/// la-pipopipette: the last line drawn and its mover (app-ui: Last move blinks
/// in the mover's colour).
pub struct GameLastMoveView {
    /// The edge.
    pub edge: GameEdgeView,
    /// The player who drew it.
    pub mover: UserRef,
    /// Whether this user drew it.
    pub yours: bool,
}

/// la-pipopipette: an edge orientation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOrientation {
    /// Between a dot and the dot to its right.
    Horizontal,
    /// Between a dot and the dot below it.
    Vertical,
}

/// la-pipopipette: the largest board a game may use, advertised by the server
/// (`ServerInfo.Limits`). The new-game picker bounds its width and height by it.
pub struct GameBoardMax {
    /// The most boxes vertically.
    pub box_rows: u32,
    /// The most boxes horizontally.
    pub box_cols: u32,
}

/// la-pipopipette: a captured box and its owner.
pub struct GameBoxView {
    /// The box row.
    pub row: u32,
    /// The box column.
    pub col: u32,
    /// Who owns it.
    pub owner: UserRef,
}

/// no-games: Each game has its own switch. A game a user can turn on or off.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameName {
    /// Pipopipette: on until the user turns it off.
    Pipopipette,
    /// Vyrds: off until the user turns it on.
    Vyrds,
}

/// vyrds-games: Seats are filled with the game events. Where the seats of a
/// Vyrds game stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VyrdsSeatPhase {
    /// Invitees have not all answered.
    Waiting,
    /// The game is being played; the referee holds its state.
    Active,
    /// The game was cancelled before it began.
    Cancelled,
}

/// game-exit: Every game has a way out on this device. The one way out a game
/// has for this device's user, which the app offers in the opened game.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameExitView {
    /// None is needed: the game is over, cancelled or cleared.
    None,
    /// End the game for everyone: a waiting game its starter gives up, or a
    /// Vyrds game the referee never opened.
    Cancel,
    /// Turn an invitation down.
    Decline,
    /// Give the seat of a waiting game back.
    Leave,
    /// Give a game that is being played up.
    Resign,
    /// Take a game the user holds no seat in off this device's bar.
    HideGame,
}

/// vyrds-games: Seats are filled with the game events. The seats of one Vyrds
/// game, for this device's user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VyrdsSeatsInfo {
    /// The 16-byte game id.
    pub game_id: Vec<u8>,
    /// Where the seats stand.
    pub phase: VyrdsSeatPhase,
    /// The user who started the game.
    pub starter: Option<UserRef>,
    /// The players who have joined so far, in start order.
    pub joined: Vec<UserRef>,
    /// The invitees who have not answered yet.
    pub waiting_for: Vec<UserRef>,
    /// The invitees who declined.
    pub declined: Vec<UserRef>,
    /// The order of play once the game is active; empty until then.
    pub order: Vec<UserRef>,
    /// This user is an invitee who has not answered.
    pub you_can_join: bool,
    /// This user started the game and may begin it early.
    pub you_can_begin: bool,
    /// This user holds a seat of the active game.
    pub you_are_player: bool,
    /// This user's way out of the game.
    pub exit: GameExitView,
    /// This user cleared the game from this device: it has no chip.
    pub cleared: bool,
    /// This user gave up their part in the game.
    pub you_left: bool,
}

/// vyrds-games: Vyrds payloads are bytes to vyajena. One Vyrds game as the
/// referee last described it to this device. `view`, `ruleset` and `refusal`
/// are `vyrds.v1` bytes for the game widget: the bridge passes them on
/// untouched, and Dart draws them and keeps none of them.
#[derive(Clone, PartialEq, Eq)]
pub struct VyrdsTableInfo {
    /// The number of accepted moves.
    pub move_number: u32,
    /// This device's own view, with its user's rack, when it holds a current
    /// one; otherwise the table with no rack. Empty before the referee's first
    /// answer.
    pub view: Vec<u8>,
    /// Whether `view` is this device's own view.
    pub own: bool,
    /// The game's ruleset; empty until the referee sent it.
    pub ruleset: Vec<u8>,
    /// The refusal of this device's last move; empty when there is none.
    pub refusal: Vec<u8>,
    /// A move of this device waits for the referee.
    pub move_waiting: bool,
}

/// no-games: an unfinished game the user is in, which turning games off
/// resigns.
pub struct UnfinishedGameView {
    /// The conversation it is in.
    pub chat_id: i64,
    /// The 16-byte game id.
    pub game_id: Vec<u8>,
}

/// la-pipopipette: one player's box count.
pub struct GameScoreView {
    /// The player.
    pub user: UserRef,
    /// Their box count.
    pub boxes: u32,
}

/// la-pipopipette: the outcome of a finished game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameOutcomeView {
    /// One player had the most boxes, or outlasted the rest.
    Winner {
        /// The winner.
        user: UserRef,
    },
    /// The top box count was shared.
    Tie {
        /// The tied players.
        users: Vec<UserRef>,
    },
    /// Cancelled before a move was played.
    NoContest,
}

/// la-pipopipette: the full state of one game as the app renders it (change
/// `la-pipopipette`). A spectator has `you_are_player` false and never
/// `your_turn`, so the board is read-only for them.
pub struct GameView {
    /// The 16-byte game id.
    pub game_id: Vec<u8>,
    /// Boxes vertically.
    pub box_rows: u32,
    /// Boxes horizontally.
    pub box_cols: u32,
    /// The resolved turn order.
    pub players: Vec<UserRef>,
    /// Every drawn edge.
    pub drawn: Vec<GameEdgeView>,
    /// Every captured box.
    pub boxes: Vec<GameBoxView>,
    /// Players who resigned or dropped out.
    pub resigned: Vec<UserRef>,
    /// Each player's box count, in turn order.
    pub scores: Vec<GameScoreView>,
    /// Whose turn it is; unset when finished or not yet active.
    pub player_on_turn: Option<UserRef>,
    /// Whether this user is a player (false for a spectator).
    pub you_are_player: bool,
    /// Whether it is this user's turn now: false while their own move is still
    /// sending.
    pub your_turn: bool,
    /// Whether this user's own move in this game is still sending (the board is
    /// read-only until it is accepted or fails).
    pub move_sending: bool,
    /// Whether the game is still gathering its roster (defined, not active, not
    /// finished).
    pub waiting: bool,
    /// Whether this user may still join: a pending named invite, or an open seat.
    pub you_can_join: bool,
    /// Whether this user is the starter and may begin early now (≥2 joined).
    pub you_can_begin: bool,
    /// The starter, once a game is defined.
    pub starter: Option<UserRef>,
    /// How many players have joined so far.
    pub joined: u32,
    /// Open seats still unclaimed.
    pub open_seats: u32,
    /// The per-move clock in milliseconds, or null for no timeout.
    pub move_timeout_ms: Option<u32>,
    /// The server-accept-time deadline (Unix ms) for the current move when a
    /// clock is set and the game is live; the app counts down to it and reports a
    /// timeout once past.
    pub turn_deadline_ms: Option<i64>,
    /// Whether the roster is full and play has begun.
    pub active: bool,
    /// Whether the game is over.
    pub finished: bool,
    /// The result, once finished.
    pub outcome: Option<GameOutcomeView>,
    /// The legal moves for the player on turn (a board widget may hint these).
    pub legal_moves: Vec<GameEdgeView>,
    /// The last valid move; unset before the first move.
    pub last_move: Option<GameLastMoveView>,
    /// This user's way out of the game.
    pub exit: GameExitView,
    /// This user cleared the game from this device: it has no chip.
    pub cleared: bool,
    /// This user gave up their part in the game.
    pub you_left: bool,
}

/// Who a mention points at (message-content: Mentions).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum MentionTarget {
    /// One user.
    User {
        /// The user.
        user: UserRef,
    },
    /// Every member.
    Everyone,
    /// A channel, which mentions no user.
    Channel {
        /// Its id (hex), as `ChannelInfo.channel_id`.
        channel_id: String,
    },
}

/// One mention in a text, as a range of UTF-16 code units (Dart string
/// indices; mentions design D1).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MentionSpan {
    /// Who it points at.
    pub target: MentionTarget,
    /// First code unit of the range.
    pub start: u32,
    /// Code units in the range.
    pub length: u32,
}

/// What the answered message was, so the reply preview renders correctly even
/// without the original (message-content: Reply quote describes the original's
/// kind).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplyKind {
    /// A text message: show the quoted text.
    Text,
    /// A picture: show a picture preview (its caption is the quote, if any).
    Image,
    /// A voice message: show a mic glyph and the duration.
    Audio,
    /// A video message: show a video glyph and "Video".
    Video,
}

/// What a reply answers (message-content: Replies; Reply quote describes the
/// original's kind).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyQuote {
    /// The user who sent the original.
    pub to: UserRef,
    /// The quote of the original, at most 100 characters, only to be shown
    /// (empty for a voice original; `kind` then says what to render).
    pub quote: String,
    /// What the original was, for the preview.
    pub kind: ReplyKind,
    /// For a voice original, its length in milliseconds (0 otherwise).
    pub duration_ms: u32,
    /// For a picture original, its ThumbHash (empty otherwise): the app decodes
    /// it to a blurred thumbnail for the quote, the same blur the image bubble
    /// shows, so it works without holding the original.
    pub thumbhash: Vec<u8>,
    /// The original's local id when this device has it (tap to jump).
    pub original_id: Option<i64>,
    /// The original was deleted and this device holds the delete, so the quote
    /// shows "deleted message" instead of the snapshot (message-deletion:
    /// Deleting media and replies).
    pub original_deleted: bool,
}

/// Where an own message stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SendState {
    /// Stored; the server has not accepted it yet (⏳).
    Sending,
    /// The server accepted it (✓).
    Accepted,
    /// The server rejected it.
    Failed {
        /// Why, for display.
        reason: String,
    },
    /// Held because this device is wedged behind the group's epoch and out of
    /// sync (group-membership: Orphaned device self-recovery). Its text is
    /// kept and sent once the device re-syncs: shown as waiting to re-sync, not
    /// a silent ⏳ and not failed.
    OutOfSync,
}

/// A chat message, received or sent by this device.
#[frb]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatMessage {
    /// The core's local id.
    pub id: i64,
    /// The chat it is in: 0 is the main group, else a DM (change `dms`).
    pub chat_id: i64,
    /// The sending user.
    pub sender: UserRef,
    /// The sending device, hex.
    pub sender_device: String,
    /// Whether this device sent it (only these show ⏳/✓).
    pub outgoing: bool,
    /// Whether this device's user sent it, from any of their devices: shown
    /// right-aligned with no sender label (app-ui: Chat screen).
    pub own_user: bool,
    /// The body.
    pub body: ChatBody,
    /// The mentions in a text body or an image's caption, in text order;
    /// empty otherwise.
    pub mentions: Vec<MentionSpan>,
    /// Whether it mentions this device's user or everyone (from another
    /// user): highlighted (app-ui: Mentions of me).
    pub mentions_me: bool,
    /// What it answers, if it is a reply.
    pub reply: Option<ReplyQuote>,
    /// The sender's clock when sent.
    pub sent_at_ms: Option<i64>,
    /// When the server accepted it; unset while sending.
    pub accepted_at_ms: Option<i64>,
    /// For own messages, where it stands; unset for received ones.
    pub status: Option<SendState>,
    /// The reactions to it, oldest reactor first (change `pet-reactions`).
    #[frb(default = "const []")]
    pub reactions: Vec<ReactionView>,
}

/// One user's reaction to a message (pet-reactions: The reactor's own pet).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReactionView {
    /// Who reacted.
    pub user: UserRef,
    /// Whether that is this device's user.
    pub own: bool,
    /// The pose they picked.
    pub pose: ReactionPose,
    /// The species of their own pet; unset while it is not known.
    pub species: Option<PetSpecies>,
}

/// A pose a user reacts with, in the picker's order (pet-reactions: React with
/// a pet pose).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactionPose {
    /// A raised thumb.
    ThumbsUp,
    /// A heart.
    Heart,
    /// Laughing with tears of joy.
    Laughing,
    /// Wide eyes and an open mouth.
    Surprised,
    /// A tear and a frown.
    Sad,
    /// Praying hands.
    PrayingHands,
    /// Lowered brows and a frown.
    Angry,
}

/// What a chat is (app-ui: Chat list, changes `dms`, `lobby-multi-group`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatKindInfo {
    /// The system lobby, shown as the fixed name "lobby".
    Lobby,
    /// An admin-created named group.
    Group {
        /// The name the admin set; unset until then (the app shows
        /// "Unnamed group").
        name: Option<String>,
        /// The admin closed it: history only.
        closed: bool,
    },
    /// A channel the user joined, shown as `#name`.
    Channel {
        /// Its name without `#`; unset until the admin's directory names it.
        name: Option<String>,
        /// The admin archived it: history only.
        archived: bool,
    },
    /// A DM with `peer`.
    Dm {
        /// The other user.
        peer: UserRef,
        /// None of the peer's devices is in it yet: own messages wait.
        waiting: bool,
        /// The peer was removed: history only.
        closed: bool,
    },
}

/// One channel in the Channels list (channels: Browse and read without
/// joining).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChannelInfo {
    /// Its chat id (negative); readable whether joined or not.
    pub chat_id: i64,
    /// Its id (hex), the same on every device, which a mention names.
    pub channel_id: String,
    /// Its name without `#`.
    pub name: String,
    /// The user joined it.
    pub joined: bool,
    /// The admin archived it (listed only while joined).
    pub archived: bool,
    /// Unread messages; 0 unless joined.
    pub unread: u32,
    /// When its newest message was stored.
    pub last_message_at_ms: Option<i64>,
}

/// One chat in the chat list (app-ui: Chat list).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSummary {
    /// Its id: 0 is the lobby.
    pub chat_id: i64,
    /// Lobby, named group or DM.
    pub kind: ChatKindInfo,
    /// Received messages after the read mark (local-notifications: One unread
    /// rule).
    pub unread: u32,
    /// Whether `unread` counts toward totals (the DM total, the badge): not
    /// muted and not closed.
    pub counts_in_total: bool,
    /// Mentions of this user not seen yet.
    pub unseen_mentions: u32,
    /// When its newest message was stored.
    pub last_message_at_ms: Option<i64>,
    /// This conversation is individually muted (notification-prefs: Mute a
    /// conversation); whole-app mute is shown globally via [`Core::app_muted`].
    pub muted: bool,
    /// This device holds no history from before it joined and no backfill has
    /// arrived yet (app-ui: A joining device makes missing history clear).
    pub history_floor: bool,
}

/// What kind of conversation a notification is about (local-notifications: The
/// device builds the notification locally).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationConversationKind {
    /// A DM.
    Dm,
    /// An admin-created named group.
    NamedGroup,
    /// The system lobby.
    Lobby,
}

/// One conversation with unread messages: its type and unread count, never a
/// sender, body or caption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationNotification {
    /// The conversation (0 is the lobby): the app groups by it and opens it on a tap.
    pub chat_id: i64,
    /// Its type.
    pub kind: NotificationConversationKind,
    /// A named group's local name; unset for a DM, the lobby, or an unnamed group.
    pub name: Option<String>,
    /// Unread messages, as the chat list counts them.
    pub unread: u32,
}

/// An admin-event that changed the user's own access
/// (local-notifications: Admin-event notifications are fixed, content-free
/// phrases).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdminEventType {
    /// The user was removed from a named group.
    Removed,
    /// A conversation the user is in was closed.
    Closed,
    /// The user was added to a new named group.
    Added,
}

/// One pending admin-event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdminEventNotification {
    /// Its id: pass the largest to `Core::clear_admin_events` once notified.
    pub id: i64,
    /// What happened.
    pub event: AdminEventType,
    /// The conversation's type.
    pub kind: NotificationConversationKind,
    /// The conversation, if the device still has it.
    pub chat_id: Option<i64>,
    /// A named group's local name, if known.
    pub name: Option<String>,
}

/// How a finished game turned out for the local user, first person only
/// (local-notifications: Game over raises a first-person notification).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOverOutcomeView {
    /// The local user won.
    Won,
    /// The local user lost.
    Lost,
    /// The local user tied for the top.
    Tied,
}

/// One finished game whose game-over the local player has not yet seen: metadata
/// only, never an opponent's name or any message content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameNotification {
    /// The conversation the game was in (0 is the lobby): the app groups and
    /// opens by it.
    pub chat_id: i64,
    /// Its type.
    pub kind: NotificationConversationKind,
    /// A named group's local name, for "in Work"; unset for a DM, the lobby or an
    /// unnamed group.
    pub name: Option<String>,
    /// The 16-byte game id, to open the game and to mark it seen.
    pub game_id: Vec<u8>,
    /// Won, lost or tied, relative to the local user.
    pub outcome: GameOverOutcomeView,
    /// The local player's box count.
    pub your_score: u32,
    /// The highest opposing box count.
    pub top_other_score: u32,
}

/// Names one game-over to mark seen (`Core::clear_game_notifications`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameNotificationRef {
    /// The conversation the game is in (0 is the lobby).
    pub chat_id: i64,
    /// The 16-byte game id.
    pub game_id: Vec<u8>,
}

/// What to show as notifications right now (local-notifications: The device
/// builds the notification locally): metadata only, so no sender or text exists
/// in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationSummaryView {
    /// Conversations with unread messages that may notify (not muted, not closed).
    pub conversations: Vec<ConversationNotification>,
    /// Pending admin-events that may notify.
    pub admin_events: Vec<AdminEventNotification>,
    /// Finished games the local player has not yet seen that may notify.
    pub games: Vec<GameNotification>,
    /// The unread total across `conversations`.
    pub total_unread: u32,
}

/// The connection to the server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionStatus {
    /// Connecting or reconnecting with backoff.
    Connecting,
    /// Authenticated, with the stream open.
    Connected,
    /// Not connected; the core retries while started.
    Disconnected,
}

/// The server's answer when this device asked to be added again
/// (group-membership: Re-add after an unusable Welcome).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReaddAnswer {
    /// The admin's device (or another of the user's) will re-add it.
    Asked,
    /// Not in the group yet: it waits for its first add.
    NotAMember,
    /// A Welcome for it is still on its way.
    WelcomeQueued,
    /// It already waits to be re-added.
    AlreadyWaiting,
    /// It asked too often today; it asks again at a later start.
    LimitReached,
}

/// A user's manual presence flag as the app shows it (manual-presence, change
/// `manual-presence`). `Unknown` means this device has learned no flag for the
/// user, and the app draws no dot rather than guessing a colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PresenceStatus {
    /// The user chose to appear online (green).
    Online,
    /// The user chose to appear offline (red).
    Offline,
    /// No flag known for this user; show no dot.
    Unknown,
}

/// Which push service a token is for (device-identity: Push token
/// registration).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PushPlatform {
    /// Firebase Cloud Messaging (Android).
    Fcm,
    /// Apple Push Notification service (iOS).
    Apns,
}

/// One event from the core, in the core's order (client-runtime: Events in
/// order).
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::large_enum_variant,
    reason = "Message carries the full ChatMessage while most variants are unit; \
              this enum crosses the flutter_rust_bridge boundary and is built per \
              inbound event, so boxing it to equalize variants is not worth the \
              allocation and bindings churn. Pre-existing, surfaced the first time \
              clippy ran on this crate."
)]
pub enum CoreEvent {
    /// A message was received and stored.
    Message {
        /// The message.
        message: ChatMessage,
    },
    /// An own message changed status.
    SendStatus {
        /// The message's local id.
        id: i64,
        /// Its new status.
        status: SendState,
    },
    /// A user's stored profile changed: a new value, or dropped after
    /// `IdentityKeyChanged` (both unset). An equal re-send emits nothing.
    ProfileChanged {
        /// The user.
        user: UserRef,
        /// The display name, if set.
        display_name: Option<String>,
        /// The "about" text, if set.
        about: Option<String>,
    },
    /// A message arrived that this device cannot read.
    Unreadable {
        /// Who the server says sent it.
        sender: Option<UserRef>,
        /// When the server accepted it.
        accepted_at_ms: Option<i64>,
        /// The chat it was for.
        chat_id: i64,
    },
    /// Messages up to this time expired before this device fetched them.
    Gap {
        /// `accepted_at` of the newest expired message.
        newest_expired_at_ms: i64,
        /// The chat they were for.
        chat_id: i64,
    },
    /// The reactions in a chat changed (change `pet-reactions`): the app re-reads
    /// its history.
    ReactionsChanged {
        /// The chat.
        chat_id: i64,
    },
    /// The chat list changed: a DM was opened, joined, got its peer's first
    /// device, or was closed (change `dms`).
    ChatsChanged,
    /// The user viewed a conversation up to its newest message. The app clears
    /// that conversation's posted notifications on this, the same way a
    /// notification tap does (local-notifications: Reading a conversation clears
    /// its notifications).
    ChatRead {
        /// The conversation that was read (0 is the lobby).
        chat_id: i64,
    },
    /// A La Pipopipette game changed in a chat (change `la-pipopipette`): a
    /// start, join, move or resign was applied. The app re-reads the board with
    /// `game_state(chat_id, game_id)`.
    GameChanged {
        /// The chat the game is in (0 is the lobby).
        chat_id: i64,
        /// The 16-byte game id.
        game_id: Vec<u8>,
    },
    /// The user's mute set changed (notification-prefs: Mute preference sync): a
    /// snapshot was adopted from the server, or this device's own mute/unmute
    /// took effect. The app re-reads the chats' `muted` flags and `app_muted`.
    MutePrefsChanged,
    /// This device was removed for inactivity; messages since then were not
    /// kept for it.
    RemovedForInactivity {
        /// Start of the missed period.
        missed_since_ms: i64,
    },
    /// This device was re-added after a removal.
    Rejoined,
    /// A device may be re-added to a chat, pending an explicit human action
    /// (group-membership: Approved devices return without a person). The app shows a
    /// prompt; nothing is added until `confirm_readd` is called.
    ReaddPrompt {
        /// The chat the device would be re-added to (0 is the lobby).
        chat_id: i64,
        /// The user whose device it is.
        user: UserRef,
        /// The device to re-add, hex.
        device: String,
    },
    /// Some of `Core::readd_questions` settled themselves: the device is back,
    /// was removed, or its chat was closed.
    ReaddQuestionsChanged,
    /// People joined a named group, a DM or the channels group while this device
    /// was away. Shown the way anyone joining is; the lobby uses
    /// `MembersChanged`.
    PeopleJoined {
        /// The chat they joined.
        chat_id: i64,
        /// Who joined.
        users: Vec<UserRef>,
    },
    /// A name of an own device changed: re-read `Core::own_devices`.
    DeviceNamesChanged,
    /// On a server admin's device: re-read `Core::quiet_devices`.
    QuietDevicesChanged,
    /// On a lobby admin's device: re-read `Core::waiting_people`.
    WaitingPeopleChanged,
    /// invite-proof: somebody came into the lobby with an invite this device
    /// revoked, or that let in another person before.
    InviteMisused {
        /// Who came in.
        user: UserRef,
    },
    /// admin-recovery: Admin re-key forces peer re-trust. The admin's key
    /// changed; this device stays out of their lobby until the user compared the
    /// safety number (`Core::held_admin`).
    LobbyHeld {
        /// The admin.
        user: UserRef,
    },
    /// invite-proof: the server offered a lobby nobody known signed; this device
    /// did not join it.
    FalseLobby,
    /// group-roster: Reconciler surfaces drift (change `roster-of-record`). A
    /// non-revoked device is in a group but its user is not a current member of
    /// the roster of record. The app shows a prompt; the admin may remove it with
    /// `remove_from_group`. Advisory: nothing changes until then.
    RemovePrompt {
        /// The chat the extra device is in (0 is the lobby).
        chat_id: i64,
        /// The user whose device it is.
        user: UserRef,
        /// The extra device, hex.
        device: String,
    },
    /// A chat is out of sync: this device is wedged behind the group's epoch
    /// and cannot self-recover, so the app shows an "out of sync — re-sync"
    /// affordance (app-ui: Out-of-sync re-sync affordance). Cleared on re-add
    /// (`Rejoined` / `JoinedGroup`).
    OutOfSync {
        /// The chat that is out of sync (0 is the lobby).
        chat_id: i64,
    },
    /// A known user's identity key changed.
    IdentityKeyChanged {
        /// The user.
        user: UserRef,
    },
    /// The server's TLS key does not match the pin; the core stopped connecting.
    ServerIdentityError,
    /// The server refused this app as older than its minimum; the core stopped
    /// connecting and the app shows its blocking update screen (app-ui: Update
    /// nudge).
    UpdateRequired {
        /// The server's minimum app version.
        min_app_version: String,
    },
    /// This device was removed from the group (revoked); the core stopped
    /// connecting and history stays readable.
    Removed,
    /// This device joined the group from a Welcome.
    JoinedGroup,
    /// The group's member devices changed. Empty lists when this device
    /// created or joined the group (no notices for its own join).
    MembersChanged {
        /// Devices added.
        added: Vec<MemberDevice>,
        /// Devices removed.
        removed: Vec<MemberDevice>,
        /// The committer's user; unset when this device joined.
        by: Option<UserRef>,
        /// Those of `added` and `removed` that changed automatically
        /// (inactivity Removes and re-adds): no notice for them.
        automatic: Vec<MemberDevice>,
    },
    /// This device refused a commit and cannot follow the group until
    /// re-added.
    CommitRefused {
        /// Why, for display.
        reason: String,
    },
    /// This device asked the server to be added again (group-membership: Re-add
    /// after an unusable Welcome).
    ReaddRequested {
        /// What the server answered.
        outcome: ReaddAnswer,
    },
    /// The connection state changed.
    Connection {
        /// The new state.
        status: ConnectionStatus,
    },
    /// A manual presence flag changed (manual-presence: change `manual-presence`):
    /// `user` is unset when this device's own flag changed, and set to the peer
    /// whose flag was updated otherwise. The app re-reads `my_presence` or
    /// `presence_of`.
    PresenceChanged {
        /// The peer whose flag changed, or unset for this user's own flag.
        user: Option<UserRef>,
    },
    /// no-games: this admin device removed `user`, who turned games off, from
    /// the game group `chat_id`. Shown on this device only.
    GamesOffRemoved {
        /// The game group.
        chat_id: i64,
        /// The member who turned games off.
        user: UserRef,
    },
    /// An event this bridge version does not know yet.
    Other,
}

/// app-ui: Your devices. One of this user's devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnDeviceView {
    /// The device, hex.
    pub device: String,
    /// Its name; unset while this device does not know it (show a short id).
    pub name: Option<String>,
    /// Whether it is the device in use, which is never revoked here.
    pub this_device: bool,
    /// When it was registered or linked, if known.
    pub created_at_ms: Option<i64>,
    /// When the server last had a connection of it, if ever.
    pub last_seen_at_ms: Option<i64>,
    /// Whether it is paused in at least one group.
    pub paused: bool,
    /// Whether it holds the user's identity key; unset when this device cannot
    /// tell.
    pub holds_identity_key: Option<bool>,
}

/// read-state-sync: Device names stay between a user's own devices. The name of
/// one of this user's devices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceNameView {
    /// The device, hex.
    pub device: String,
    /// Its name.
    pub name: String,
}

/// group-membership: Approved devices return without a person. A device waiting
/// for this user's agreement to be back in a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReaddQuestionView {
    /// The chat it would be back in (0 is the lobby).
    pub chat_id: i64,
    /// Its user.
    pub user: UserRef,
    /// The device, hex.
    pub device: String,
    /// The user agreed already; it is added on the next connection.
    pub agreed: bool,
    /// When it asked.
    pub asked_at_ms: i64,
}

/// app-ui: Return setting in group info. "Let paused devices return by
/// themselves" in one group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReturnSettingView {
    /// Whether they do.
    pub auto_return: bool,
    /// Whether this user is an admin of the group, who may change it.
    pub is_admin: bool,
    /// The members whose app must update first; the switch is disabled while
    /// there is one.
    pub needs_update: Vec<UserRef>,
}

/// self-rejoin: A waiting return never blocks the user. This device waits to be
/// back in a chat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitingReturnView {
    /// Somebody has to agree first; otherwise it comes back by itself.
    pub needs_approval: bool,
}

/// device-pause: Quiet devices list. A user with quiet devices, as a server
/// admin sees them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuietUserView {
    /// The user.
    pub user: UserRef,
    /// How many devices the user has in all.
    pub device_count: u32,
    /// How many of them are quiet, the dismissed ones included.
    pub quiet_count: u32,
    /// The quiet devices that were not dismissed, the longest quiet first.
    pub devices: Vec<QuietDeviceView>,
}

/// One quiet device. It has no name: the admin's device never learns one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuietDeviceView {
    /// The device, hex: what nudge, evict and dismiss take, not for display.
    pub device: String,
    /// When the server last had a connection of it, if ever.
    pub last_seen_at_ms: Option<i64>,
    /// Its app is too old for pausing, so it holds its groups back.
    pub holds_groups_back: bool,
}

/// device-pause: Nudge a quiet device. What came of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NudgeResult {
    /// The wake was sent.
    Sent,
    /// The device has no push token: it cannot be reached.
    NoPushToken,
    /// It was nudged in the last 24 hours already.
    LimitReached,
}

/// A user's profile.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProfileInfo {
    /// The display name, if set.
    pub display_name: Option<String>,
    /// The "about" text, if set.
    pub about: Option<String>,
    /// The user's pet as other members see it: unset when they have none to
    /// show (change `activity-pet-visible-to-others`).
    pub pet: Option<MemberPetView>,
}

/// The coarse state of a member's pet (change `activity-pet-visible-to-others`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetBand {
    /// Fit.
    Healthy,
    /// Hungry.
    Hungry,
    /// Weak: the inactivity removal is near.
    Weak,
    /// Overfed.
    Overfed,
    /// Dead.
    Dead,
}

/// A member's pet as others see it: a species, a name and a coarse band, never
/// a live animation (change `activity-pet-visible-to-others`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemberPetView {
    /// Its species.
    pub species: PetSpecies,
    /// Its name.
    pub name: String,
    /// Its coarse state; unset when the member does not share their pet's mood.
    pub band: Option<PetBand>,
}

/// A report the admin received, parsed from a report `Content.Text`
/// (moderation: The admin sees reports, change `report-and-block`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportView {
    /// The reported user.
    pub reported: UserRef,
    /// The reporter's short reason.
    pub reason: String,
    /// What the report points at.
    pub kind: ReportKindInfo,
}

/// What a report points at (moderation: The admin sees reports).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportKindInfo {
    /// A group/lobby message the admin already holds, referenced by group id and
    /// wire message id (both lowercase hex).
    Group {
        /// The MLS group id, hex.
        group_id: String,
        /// The offending message's wire id, hex.
        msg_id: String,
    },
    /// A DM message, with a capped quote of the offending text.
    Dm {
        /// The quote of the offending message.
        quote: String,
    },
    /// A whole user, with no message reference or quote.
    User,
}

/// A group member device.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MemberDevice {
    /// The device's user.
    pub user: UserRef,
    /// The device, hex.
    pub device: String,
}

/// A user's verified-identity badge, as the app shows it
/// (invite-verified-identity). Two verified tiers plus the admin's intrinsic
/// badge; `Unverified` draws no badge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VerifiedStatus {
    /// No valid verified attestation (or it went stale on a re-key).
    Unverified,
    /// Verified through an ordinary invite ("Verified · invite").
    Invite,
    /// Verified through a shared-secret challenge ("Verified · shared secret").
    Challenge,
    /// A later revocation un-verified the user.
    Revoked,
    /// The admin, intrinsically verified.
    Admin,
}

/// The result of an admin verifying a joiner's challenge answer
/// (invite-verified-identity: Challenge invite binds a shared-secret answer to
/// the joiner's key).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChallengeResult {
    /// The proof matched: a shared-secret badge was minted.
    Verified,
    /// The joiner has not uploaded a proof yet; try again later.
    ProofNotUploaded,
    /// A proof was uploaded but does not match the agreed answer.
    WrongAnswer,
    /// This admin device holds no agreed answer for the user.
    NoChallenge,
}

/// A typeable "paper invite" to share out of band (invite-verified-identity: a
/// paper invite is typeable and preserves pinned TLS). All four fields are
/// entered by hand on the joining device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaperInvite {
    /// The relay address (`host:port`).
    pub relay_address: String,
    /// The user id the invite creates.
    pub user: UserRef,
    /// The one-time invite code.
    pub code: String,
    /// The short TLS pin fingerprint, grouped for reading.
    pub fingerprint: String,
}

/// Why a person waits for the admin (invite-proof: People without a valid proof
/// wait for the admin).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitingReasonView {
    /// The server has no proof of an invite: an old app, or an invite nobody made.
    NoProof,
    /// The proof is not valid.
    FalseProof,
    /// The invite has expired.
    Expired,
    /// The invite was revoked.
    Revoked,
    /// The invite let in somebody else before.
    UsedByAnother,
}

/// A person who waits for the admin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingPersonView {
    /// Who the server says it is.
    pub user: UserRef,
    /// Why they are not in.
    pub reason: WaitingReasonView,
    /// Since when they wait.
    pub since_ms: i64,
}

/// An invite the admin created.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviteInfo {
    /// The single-use code (for revoking).
    pub code: String,
    /// The user id it creates.
    pub user: UserRef,
    /// When it expires unless used.
    pub expires_at_ms: i64,
    /// The invite text to share (design D5); unset in `list_invites`.
    pub text: Option<String>,
}

/// What an invite text names, shown before joining (app-ui: Join from an
/// invite).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvitePreview {
    /// The user id the invite creates.
    pub user: UserRef,
    /// The relay's `host:port`.
    pub relay_address: String,
}

/// A pet species (change `activity-pet-sprites`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetSpecies {
    /// Mischievous, curious, playful.
    Raccoon,
    /// Quirky, cheerful, unusual.
    Axolotl,
    /// Bright, chatty, a little anxious (change `activity-pet-health`).
    Canary,
}

/// What the pet is showing (change `activity-pet-sprites`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetAnimation {
    /// Balanced use.
    Idle,
    /// Fit and cheerful.
    Happy,
    /// Inactive for a while.
    Hungry,
    /// The inactivity removal is getting close.
    Weak,
    /// The inactivity removal is imminent.
    Critical,
    /// Overuse.
    Overfed,
    /// Asleep.
    Sleeping,
}

/// How a pet died (change `activity-pet-health`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetDeathCause {
    /// Removed for inactivity.
    Hunger,
    /// Overfed past the limit.
    Overfeeding,
}

/// Whether the user has a pet (change `activity-pet-health`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetStatus {
    /// None yet: the app asks the user to pick one.
    None,
    /// A living pet.
    Alive,
    /// A dead pet: the app asks the user to pick again.
    Dead,
}

/// The user's pet as the core derives it from activity; the app only shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct PetView {
    /// Whether there is a pet and whether it lives.
    pub status: PetStatus,
    /// Its species, when `status` is not `None`.
    pub species: Option<PetSpecies>,
    /// Its name, when `status` is not `None`.
    pub name: Option<String>,
    /// What it shows, when alive.
    pub animation: Option<PetAnimation>,
    /// The leaky bucket's fullness, 0..=1, when alive.
    pub fullness: f32,
    /// How it died, when dead.
    pub death_cause: Option<PetDeathCause>,
}

/// One animation of one species as the core draws it: the app paints each
/// pixel's palette colour and shows each frame for `frame_ms`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PetSprite {
    /// Width and height of each frame, in pixels.
    pub size: u32,
    /// `0xAARRGGBB` per palette index; index 0 is transparent.
    pub palette: Vec<u32>,
    /// The frames in play order: `size * size` palette indices each,
    /// row-major from the top-left pixel.
    pub frames: Vec<Vec<u8>>,
    /// How long each frame shows, in milliseconds.
    pub frame_ms: u32,
}

/// Which game pushes the user wants (game-push: Each user chooses every move or
/// my turn).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePushSetting {
    /// When the turn passes to the user and when a game ends (the default).
    MyTurn,
    /// Also every other player's move.
    EveryMove,
}

/// What a game push says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GamePushKind {
    /// The turn passed to the user.
    YourTurn,
    /// Another player moved.
    Move,
    /// The game finished.
    GameOver,
}

/// A game push opened on this device (game-push: Android opens a game push
/// without catching up).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GamePushView {
    /// What happened.
    pub kind: GamePushKind,
    /// The game group's wire group id: the tap opens it
    /// ([`super::core::Core::chat_for_group_id`]).
    pub group_id: Vec<u8>,
    /// The game group's name.
    pub room_name: String,
    /// The game's id.
    pub game_id: Vec<u8>,
    /// The notification text, e.g. "Your turn in Room".
    pub text: String,
}

/// hidden-game-groups: where a chat's own games stand with its hidden game
/// group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSetupView {
    /// Nothing waits.
    None,
    /// Own games wait for the hidden game group or its referee: "Setting up
    /// game…".
    SettingUp,
    /// Own games failed after the setup wait: "Couldn't set up the game", with
    /// a retry.
    Failed,
}
