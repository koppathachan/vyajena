//! [`Core`]: the app's one handle on the device core (flutter-app design D2).
//!
//! Every method forwards to [`client::Client`]; see its docs for what each
//! does. Methods are async in Dart: frb runs them on its tokio runtime (the
//! one runtime per app process, spike 1.3) or its thread pool.

use std::sync::atomic::{AtomicBool, Ordering};

use client::keystore::{KeyStoreConfig, open_key_store};
use client::{
    ChatId, Client, ClientConfig, EventStream, MessageId, MuteTarget, Presence, ReportTarget,
    UserId,
};
use tokio::sync::Mutex;

use super::error::{CoreError, CoreErrorKind};
use super::text;
use super::types::{
    AccountClassView, CardDefaultsView, ChallengeResult, ChannelInfo, ChatMessage, ChatSummary,
    CoreEvent, DeviceNameView, GalleryImageView, GameBoardMax, GameName, GameNotificationRef,
    GameOrientation, GamePushSetting, GamePushView, GameSetupView, GameView, InviteInfo,
    MemberDevice, MentionSpan, NotificationSummaryView, NudgeResult, OwnDeviceView, PaperInvite,
    PetAnimation, PetSpecies, PetSprite, PetView, PresenceStatus, ProfileInfo, PushPlatform,
    QuietUserView, ReactionPose, ReaddQuestionView, ReportView, ReturnSettingView,
    SavedStickerView, ServerAdminsInfo, StickerSource, StickerText, UnfinishedGameView,
    UpdateAdvisory, UserRef, VerifiedStatus, VyrdsSeatsInfo, VyrdsTableInfo, WaitingPersonView,
    WaitingReturnView,
};
use crate::frb_generated::StreamSink;
use crate::map;

/// The key store profile of the app: one user per app install.
pub const KEY_STORE_PROFILE: &str = "app";

/// The device core: one per app process (D2), held by Dart's `CoreService`.
#[flutter_rust_bridge::frb(opaque)]
pub struct Core {
    client: Client,
    events: Mutex<Option<EventStream>>,
    /// Whether this core runs on the desktop (macOS) client, which withholds
    /// the outbound video path in v1 (desktop-macos: No outbound video on
    /// desktop in v1). Set by the app via [`Core::set_desktop`]; mobile leaves
    /// it false. The receive/download/play paths are unaffected.
    desktop: AtomicBool,
}

impl std::fmt::Debug for Core {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Core").finish_non_exhaustive()
    }
}

/// A file path as the text Dart takes it as.
fn path_text(path: std::path::PathBuf) -> String {
    path.to_string_lossy().into_owned()
}

fn forward<T>(result: Result<T, client::ClientError>) -> Result<T, CoreError> {
    result.map_err(map::error)
}

/// Whether `text` fits in one message (app-ui: Composer limit): encoded, it
/// is within the core's `MAX_CONTENT_BYTES`.
#[flutter_rust_bridge::frb(sync)]
pub fn text_fits(text: String) -> bool {
    client::messaging::encode_text(&text, std::time::SystemTime::now()).is_ok()
}

/// The blur a ThumbHash stands for, as a small PNG, or `None` for bytes that
/// are not a ThumbHash. The core decodes it so the app has no second ThumbHash
/// implementation.
#[flutter_rust_bridge::frb(sync)]
pub fn thumbhash_preview(thumbhash: Vec<u8>) -> Option<Vec<u8>> {
    client::media::encode::thumbhash_preview(&thumbhash)
}

/// Whether a ThumbHash encodes a transparent image. The app renders such an
/// image — a sticker — without an opaque bubble fill so its transparency reads
/// (photo-sticker: Sticker is an image; app-ui: Create a sticker). `false` for
/// bytes that are not a ThumbHash. The core decodes it.
#[flutter_rust_bridge::frb(sync)]
pub fn thumbhash_is_transparent(thumbhash: Vec<u8>) -> bool {
    client::media::encode::thumbhash_is_transparent(&thumbhash)
}

/// The text drawn into the sticker `webp`, for reading aloud, or `None` when its file
/// carries none (photo-sticker: Text drawn into a sticker).
#[flutter_rust_bridge::frb(sync)]
pub fn sticker_text(webp: Vec<u8>) -> Option<String> {
    client::media::sticker::text_of(&webp)
}

/// Whether the video sticker `webp` carries a sound the app can play (video-sticker:
/// Sound in a video sticker).
#[flutter_rust_bridge::frb(sync)]
pub fn sticker_has_sound(webp: Vec<u8>) -> bool {
    client::media::sticker::sound_of(&webp).is_some()
}

/// The activity pet's sprite for `species` showing `animation` (change
/// `activity-pet-sprites`): the core owns the art and its timing; the app
/// only paints the pixels.
#[flutter_rust_bridge::frb(sync)]
pub fn pet_sprite(species: PetSpecies, animation: PetAnimation) -> PetSprite {
    map::pet_sprite(client::pet::sprite(
        map::pet_species(species),
        map::pet_animation(animation),
    ))
}

/// The still picture of `species` in the reaction `pose` (pet-reactions:
/// Reaction art comes from the core).
#[flutter_rust_bridge::frb(sync)]
pub fn reaction_sprite(species: PetSpecies, pose: ReactionPose) -> PetSprite {
    map::pet_sprite(client::pet::reaction_sprite(
        map::pet_species(species),
        map::reaction_pose(pose),
    ))
}

/// Opens a game push with this device's game push key, with no core open and
/// no connection (game-push: Android opens a game push without catching up).
/// `kid` and `ciphertext` are the push's base64url `k` and `g` fields. `None`
/// when it does not open here: the app shows "Game update".
pub fn open_game_push(kid: String, ciphertext: String) -> Option<GamePushView> {
    client::game_push::open_push(&kid, &ciphertext)
        .ok()
        .map(|view| map::game_push_view(&view))
}

impl Core {
    /// Opens the core: the database in `data_dir` (the app's private
    /// storage) and the keys in the OS key store. The decrypted pictures
    /// are cached in `data_dir/media`: `data_dir` is the folder the platform
    /// keeps out of backups and encrypts at rest (app-ui: Data on the phone),
    /// so the cache is too. `app_version` is the app's store version, stated on
    /// every request (wire-transport: Minimum app version is enforced).
    /// `device_model` is what the platform says this device is (`iPhone16,2`,
    /// `Pixel 9`), for the name it has until its user names it; never the
    /// system's own device name.
    pub async fn open(
        data_dir: String,
        app_version: String,
        device_model: Option<String>,
    ) -> Result<Core, CoreError> {
        let key_store = tokio::task::spawn_blocking(|| {
            open_key_store(&KeyStoreConfig {
                profile: KEY_STORE_PROFILE.to_owned(),
                key_file: None,
            })
        })
        .await
        .map_err(|e| CoreError::new(CoreErrorKind::Internal, e.to_string()))?
        .map_err(|e| map::error(e.into()))?;
        let config = ClientConfig::new(data_dir, key_store).with_app_version(app_version);
        Self::open_with(match device_model {
            Some(model) => config.with_device_model(model),
            None => config,
        })
        .await
    }

    /// Opens the core with `config` (tests: a memory key store and a manual
    /// clock). Not exposed to Dart.
    #[flutter_rust_bridge::frb(ignore)]
    pub async fn open_with(config: ClientConfig) -> Result<Core, CoreError> {
        crate::logging::install();
        let mut client = forward(Client::open(config).await)?;
        let events = client.take_events();
        Ok(Core {
            client,
            events: Mutex::new(events),
            desktop: AtomicBool::new(false),
        })
    }

    /// Marks this core as the desktop (macOS) client. The macOS app calls this
    /// once at startup, before any send; mobile never does. While set, the
    /// outbound video path is withheld (desktop-macos: No outbound video on
    /// desktop in v1) — [`Core::send_video`] / [`Core::send_video_in`] refuse
    /// with [`CoreErrorKind::VideoUnsupported`]. Receiving, downloading and
    /// playing video are unaffected, as are text and image send.
    #[flutter_rust_bridge::frb(sync)]
    pub fn set_desktop(&self, desktop: bool) {
        self.desktop.store(desktop, Ordering::Relaxed);
    }

    /// Whether this core is in desktop mode (see [`Core::set_desktop`]).
    #[flutter_rust_bridge::frb(sync)]
    pub fn is_desktop(&self) -> bool {
        self.desktop.load(Ordering::Relaxed)
    }

    /// The one ordered event stream (client-runtime: Events in order). Only
    /// the first call gets it; later calls fail with
    /// [`CoreErrorKind::EventsTaken`].
    pub async fn events(&self, sink: StreamSink<CoreEvent>) -> Result<(), CoreError> {
        let mut stream = self.take_stream().await?;
        tokio::spawn(async move {
            while let Some(event) = stream.next().await {
                if sink.add(map::event(event)).is_err() {
                    break;
                }
            }
        });
        Ok(())
    }

    /// The next event, for Rust callers (the bridge tests); Dart uses
    /// [`Core::events`]. `None` once the stream was taken by `events` or the
    /// core is gone.
    #[flutter_rust_bridge::frb(ignore)]
    pub async fn next_event(&self) -> Option<CoreEvent> {
        let mut events = self.events.lock().await;
        events.as_mut()?.next().await.map(map::event)
    }

    async fn take_stream(&self) -> Result<EventStream, CoreError> {
        self.events
            .lock()
            .await
            .take()
            .ok_or_else(|| CoreError::new(CoreErrorKind::EventsTaken, "the event stream is taken"))
    }

    // --- Account ---

    /// This device's user, once registered or linked.
    pub fn user_id(&self) -> Result<Option<UserRef>, CoreError> {
        Ok(forward(self.client.user_id())?.as_ref().map(map::user))
    }

    /// This device's id (hex), once registered or linked.
    pub fn device_id(&self) -> Result<Option<String>, CoreError> {
        Ok(forward(self.client.device_id())?.map(|d| map::hex(&d)))
    }

    /// Whether this device's user is the admin.
    pub fn is_admin(&self) -> Result<bool, CoreError> {
        forward(self.client.is_admin())
    }

    /// Signs up this device from an invite text (app-ui: Join from an
    /// invite). Call [`Core::start`] next.
    pub async fn register(&self, invite_text: String) -> Result<UserRef, CoreError> {
        let invite = text::invite_bytes(&invite_text)?;
        Ok(map::user(&forward(self.client.register(&invite).await)?))
    }

    /// New device, step 1: the link request text to show (app-ui: Link a
    /// device).
    pub async fn link_request(&self) -> Result<String, CoreError> {
        Ok(text::link_request_text(&forward(
            self.client.link_request().await,
        )?))
    }

    /// Identity device: approves a link request text and returns the
    /// approval text to show back.
    pub async fn approve_link(&self, request_text: String) -> Result<String, CoreError> {
        let request = text::link_request_bytes(&request_text)?;
        Ok(text::link_approval_text(&forward(
            self.client.approve_link(&request).await,
        )?))
    }

    /// New device, step 2: completes linking with the approval text. Call
    /// [`Core::start`] next.
    pub async fn complete_link(&self, approval_text: String) -> Result<UserRef, CoreError> {
        let approval = text::link_approval_bytes(&approval_text)?;
        Ok(map::user(&forward(
            self.client.complete_link(&approval).await,
        )?))
    }

    // --- Running (app-ui: Foreground and background) ---

    /// The app-version advisory the server advertises on `ServerInfo`
    /// (app-ui: Update nudge), from an unauthenticated `GetServerInfo` against
    /// the stored relay. The app calls this before [`Core::start`] and decides
    /// whether to nudge (below the latest) or block (below the minimum, not
    /// proceeding to connect). The two strings are advertised verbatim (empty
    /// when the operator set none); the comparison, the fail-open rule and the
    /// compiled-in store link all live in the app, never the server. A network
    /// error is the app's to treat as "no advisory" (fail-open).
    pub async fn server_advisory(&self) -> Result<UpdateAdvisory, CoreError> {
        let advisory = forward(self.client.server_advisory().await)?;
        Ok(UpdateAdvisory {
            latest_app_version: advisory.latest_app_version,
            min_app_version: advisory.min_app_version,
            display_name: advisory.display_name,
        })
    }

    /// Starts (or restarts) the engine: connect, catch up, stay connected.
    pub async fn start(&self) -> Result<(), CoreError> {
        forward(self.client.start().await)
    }

    /// Stops the engine and closes the connection.
    pub fn stop(&self) {
        self.client.stop();
    }

    /// The network is back (a connectivity change): connect now instead of
    /// waiting out the backoff; does nothing while connected or after
    /// `Removed` (app-ui: Foreground and background).
    pub fn reconnect_now(&self) {
        self.client.reconnect_now();
    }

    /// Whether the core is connected right now.
    pub fn is_connected(&self) -> bool {
        self.client.is_connected()
    }

    /// Re-sync a chat the core signalled is out of sync (`CoreEvent::OutOfSync`):
    /// ask the server to re-add this wedged device. The held message keeps its
    /// id and is sent once a device able to re-add this one is online (app-ui:
    /// Out-of-sync re-sync affordance).
    pub fn request_resync(&self) {
        self.client.request_resync();
    }

    /// Confirm an advisory re-add prompt (`CoreEvent::ReaddPrompt`): verify the
    /// device's certificate and commit its re-add to the chat (group-membership:
    /// Approved devices return without a person). A no-op if no matching prompt is
    /// pending.
    pub fn confirm_readd(&self, chat_id: i64, device: String) -> Result<(), CoreError> {
        let device = map::device_id(&device)?;
        forward(self.client.confirm_readd(ChatId(chat_id), device))
    }

    /// group-membership: Approved devices return without a person. The devices
    /// waiting for this user's agreement to be back in a chat, oldest first.
    /// Works offline.
    pub fn readd_questions(&self) -> Result<Vec<ReaddQuestionView>, CoreError> {
        Ok(forward(self.client.readd_questions())?
            .iter()
            .map(map::readd_question)
            .collect())
    }

    /// The user does not want `device` (hex) back in `chat_id`, or takes back an
    /// agreement. Works offline.
    pub fn dismiss_readd(&self, chat_id: i64, device: String) -> Result<(), CoreError> {
        let device = map::device_id(&device)?;
        forward(self.client.dismiss_readd(ChatId(chat_id), device))
    }

    /// self-rejoin: A waiting return never blocks the user. Whether this device
    /// waits to be back in `chat_id`, for the chat's banner; unset once it is
    /// back or the user dismissed it. Re-read on `OutOfSync`, `ReaddRequested`,
    /// `Rejoined` and `ChatsChanged`. Works offline.
    pub fn waiting_return(&self, chat_id: i64) -> Result<Option<WaitingReturnView>, CoreError> {
        Ok(
            forward(self.client.waiting_return(ChatId(chat_id)))?.map(|wait| WaitingReturnView {
                needs_approval: wait.needs_approval,
            }),
        )
    }

    /// The user puts the banner of `chat_id` away; the device still comes back.
    /// Held messages are deleted with [`Core::delete_message`]. Works offline.
    pub fn dismiss_waiting_return(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.dismiss_waiting_return(ChatId(chat_id)))
    }

    /// self-rejoin: Return setting. The setting of the lobby, a named group or,
    /// for a channel, the channels group; unset for a DM. Works offline.
    pub fn return_setting(&self, chat_id: i64) -> Result<Option<ReturnSettingView>, CoreError> {
        Ok(forward(self.client.return_setting(ChatId(chat_id)))?
            .as_ref()
            .map(map::return_setting))
    }

    /// A group admin turns the return setting of `chat_id` on or off. `Offline`
    /// without a connection, and then nothing is left waiting; `MemberAppTooOld`
    /// while a member must update.
    pub async fn set_auto_return(&self, chat_id: i64, enabled: bool) -> Result<(), CoreError> {
        forward(self.client.set_auto_return(ChatId(chat_id), enabled).await)
    }

    /// device-pause: A paused device stays a member. The members of `chat_id`
    /// who are away: every device of theirs is paused. Works offline.
    pub fn away_members(&self, chat_id: i64) -> Result<Vec<UserRef>, CoreError> {
        let users = forward(self.client.away_members(ChatId(chat_id)))?;
        Ok(users.iter().map(map::user).collect())
    }

    // --- La Pipopipette games (change `la-pipopipette`) ---

    /// Starts a game in `chat_id` on a `box_rows`×`box_cols` board. `invitees`
    /// are the other named players in turn order; this device's user starts and
    /// goes first. `open_seats` are seats any member may claim. Returns the new
    /// 16-byte game id. Playable in a DM, a named group or the lobby.
    pub fn start_game(
        &self,
        chat_id: i64,
        box_rows: u32,
        box_cols: u32,
        invitees: Vec<UserRef>,
        open_seats: u32,
        move_timeout_ms: u32,
    ) -> Result<Vec<u8>, CoreError> {
        let invitees: Vec<UserId> = invitees.iter().map(map::user_id).collect();
        let id = forward(self.client.start_game(
            ChatId(chat_id),
            box_rows,
            box_cols,
            &invitees,
            open_seats,
            move_timeout_ms,
        ))?;
        Ok(id.to_vec())
    }

    /// Joins the game `game_id` in `chat_id`: confirms an invitation or claims an
    /// open seat first-come.
    pub fn join_game(&self, chat_id: i64, game_id: Vec<u8>) -> Result<(), CoreError> {
        forward(
            self.client
                .join_game(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// Begins the game `game_id` in `chat_id` early (starter only, once at least
    /// two players have joined); closes the remaining invites and open seats.
    pub fn begin_game(&self, chat_id: i64, game_id: Vec<u8>) -> Result<(), CoreError> {
        forward(
            self.client
                .begin_game(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// Reports the on-turn player's move-clock expiry for game `game_id` in
    /// `chat_id`. The app calls it once the per-move countdown reaches zero; every
    /// client re-validates against server accept times.
    pub fn claim_timeout(&self, chat_id: i64, game_id: Vec<u8>) -> Result<(), CoreError> {
        forward(
            self.client
                .claim_timeout(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// game-exit: Every game has a way out on this device. Takes the game
    /// `game_id` of `chat_id`, of either kind, by its one way out. It is cleared
    /// on this device at once, with no connection.
    pub fn exit_game(&self, chat_id: i64, game_id: Vec<u8>) -> Result<(), CoreError> {
        forward(
            self.client
                .exit_game(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// Plays one edge in the game `game_id` in `chat_id`. The core enforces turn
    /// and legality and refuses an illegal move.
    pub fn play_move(
        &self,
        chat_id: i64,
        game_id: Vec<u8>,
        orientation: GameOrientation,
        row: u32,
        col: u32,
    ) -> Result<(), CoreError> {
        let edge = client::games::Edge {
            orientation: match orientation {
                GameOrientation::Horizontal => client::games::Orientation::Horizontal,
                GameOrientation::Vertical => client::games::Orientation::Vertical,
            },
            row,
            col,
        };
        forward(
            self.client
                .play_move(ChatId(chat_id), map::game_id(&game_id)?, edge),
        )
    }

    /// The current state of game `game_id` in `chat_id`, or `None` if unknown. A
    /// viewer who is not a player gets a read-only view.
    pub fn game_state(
        &self,
        chat_id: i64,
        game_id: Vec<u8>,
    ) -> Result<Option<GameView>, CoreError> {
        Ok(forward(
            self.client
                .game_state(ChatId(chat_id), map::game_id(&game_id)?),
        )?
        .map(map::game_view))
    }

    /// Every game id in `chat_id`, oldest first.
    pub fn games_in_chat(&self, chat_id: i64) -> Result<Vec<Vec<u8>>, CoreError> {
        Ok(forward(self.client.games_in_chat(ChatId(chat_id)))?
            .into_iter()
            .map(|id| id.to_vec())
            .collect())
    }

    // --- Vyrds (change `vyrds-games`) ---

    /// vyrds-games: Seats are filled with the game events. Starts a Vyrds game
    /// in `chat_id` with one to three `invitees`; this device's user goes
    /// first. Returns the new 16-byte game id. Refused in a channel and on a
    /// server whose referee does not play Vyrds.
    pub fn start_vyrds_game(
        &self,
        chat_id: i64,
        invitees: Vec<UserRef>,
    ) -> Result<Vec<u8>, CoreError> {
        let invitees: Vec<UserId> = invitees.iter().map(map::user_id).collect();
        Ok(forward(self.client.start_vyrds_game(ChatId(chat_id), &invitees))?.to_vec())
    }

    /// Accepts the invitation to the Vyrds game `game_id` of `chat_id`.
    pub fn join_vyrds_game(&self, chat_id: i64, game_id: Vec<u8>) -> Result<(), CoreError> {
        forward(
            self.client
                .join_vyrds_game(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// Begins the Vyrds game `game_id` of `chat_id` early (starter only, once
    /// at least two players have joined).
    pub fn begin_vyrds_game(&self, chat_id: i64, game_id: Vec<u8>) -> Result<(), CoreError> {
        forward(
            self.client
                .begin_vyrds_game(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// The seats of the Vyrds game `game_id` of `chat_id`, or `None` if
    /// unknown.
    pub fn vyrds_game(
        &self,
        chat_id: i64,
        game_id: Vec<u8>,
    ) -> Result<Option<VyrdsSeatsInfo>, CoreError> {
        Ok(forward(
            self.client
                .vyrds_game(ChatId(chat_id), map::game_id(&game_id)?),
        )?
        .map(map::vyrds_seats))
    }

    /// The Vyrds games of `chat_id`, oldest first.
    pub fn vyrds_games(&self, chat_id: i64) -> Result<Vec<VyrdsSeatsInfo>, CoreError> {
        Ok(forward(self.client.vyrds_games(ChatId(chat_id)))?
            .into_iter()
            .map(map::vyrds_seats)
            .collect())
    }

    /// vyrds-games: Racks stay in the core and on their owner's screen. The
    /// Vyrds game `game_id` of `chat_id` as the referee last described it to
    /// this device: its own view when it holds a current one, otherwise the
    /// table with no rack. `None` if the game is unknown.
    pub fn vyrds_table(
        &self,
        chat_id: i64,
        game_id: Vec<u8>,
    ) -> Result<Option<VyrdsTableInfo>, CoreError> {
        Ok(forward(
            self.client
                .vyrds_table(ChatId(chat_id), map::game_id(&game_id)?),
        )?
        .map(map::vyrds_table))
    }

    /// vyrds-games: Moves go sealed to the referee; The game waits for the
    /// referee. Sends `vyrds_move`, a `vyrds.v1` move, sealed to the referee.
    /// It counts only once the referee answers; no second move is sent before.
    pub fn send_vyrds_move(
        &self,
        chat_id: i64,
        game_id: Vec<u8>,
        vyrds_move: Vec<u8>,
    ) -> Result<(), CoreError> {
        forward(
            self.client
                .send_vyrds_move(ChatId(chat_id), map::game_id(&game_id)?, &vyrds_move),
        )
    }

    /// vyrds-games: A late device gets its view by asking. Asks the referee
    /// for this device's view of the game. Returns false, sending nothing,
    /// while an earlier request waits or the referee is not ready.
    pub fn request_vyrds_sync(&self, chat_id: i64, game_id: Vec<u8>) -> Result<bool, CoreError> {
        forward(
            self.client
                .request_vyrds_sync(ChatId(chat_id), map::game_id(&game_id)?),
        )
    }

    /// Whether the referee of `chat_id`'s games has announced its key, so
    /// that a Vyrds game there can be played.
    pub fn vyrds_referee_ready(&self, chat_id: i64) -> Result<bool, CoreError> {
        forward(self.client.vyrds_referee_ready(ChatId(chat_id)))
    }

    /// What `vyrds_move`, a `vyrds.v1` placement, would score on the game as
    /// this device last saw it: the bytes of a `vyrds.v1` move preview, by
    /// the rules the referee judges with. The words are checked only by the
    /// referee. `None` while the device holds no view or no ruleset.
    pub fn vyrds_preview(
        &self,
        chat_id: i64,
        game_id: Vec<u8>,
        vyrds_move: Vec<u8>,
    ) -> Result<Option<Vec<u8>>, CoreError> {
        forward(
            self.client
                .vyrds_preview(ChatId(chat_id), map::game_id(&game_id)?, &vyrds_move),
        )
    }

    /// vyrds-games: Turning Vyrds off resigns unfinished games. The Vyrds
    /// games turning Vyrds off resigns, for the confirmation.
    pub fn unfinished_vyrds_games(&self) -> Result<Vec<UnfinishedGameView>, CoreError> {
        Ok(forward(self.client.unfinished_vyrds_games())?
            .into_iter()
            .map(|(chat, game_id)| UnfinishedGameView {
                chat_id: chat.0,
                game_id: game_id.to_vec(),
            })
            .collect())
    }

    /// The largest board a game may use on each side: the server-advertised
    /// maximum (`ServerInfo.Limits`), or the protocol hard ceiling before the
    /// first connect. The new-game picker bounds its width and height by this.
    pub fn game_board_max(&self) -> GameBoardMax {
        let (box_rows, box_cols) = self.client.max_game_box_sides();
        GameBoardMax { box_rows, box_cols }
    }

    // --- Push (app-ui: Push notifications) ---

    /// Registers or replaces this device's push token on the server (needs a
    /// connection; fails `offline` otherwise, and the app retries on the next
    /// connect).
    pub async fn set_push_token(
        &self,
        platform: PushPlatform,
        token: String,
    ) -> Result<(), CoreError> {
        let platform = match platform {
            PushPlatform::Fcm => client::PushPlatform::Fcm,
            PushPlatform::Apns => client::PushPlatform::Apns,
        };
        forward(
            self.client
                .set_push_token(Some(client::PushToken { platform, token }))
                .await,
        )
    }

    /// Clears this device's push token on the server: no more wake pings
    /// (notifications not allowed).
    pub async fn clear_push_token(&self) -> Result<(), CoreError> {
        forward(self.client.set_push_token(None).await)
    }

    // --- Admin (app-ui: Admin screens) ---

    /// Admin: creates the group.
    pub async fn create_group(&self) -> Result<(), CoreError> {
        forward(self.client.create_group().await)
    }

    /// Admin: adds all devices of `user` to the group.
    pub async fn add_user(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.add_user(&map::user_id(&user)).await)
    }

    /// Admin: removes `user` from the group and the server.
    pub async fn remove_user(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.remove_user(&map::user_id(&user)).await)
    }

    /// Admin: a new invite for `username`, with its text to share.
    pub async fn create_invite(&self, username: String) -> Result<InviteInfo, CoreError> {
        Ok(map::invite(forward(
            self.client.create_invite(&username).await,
        )?))
    }

    /// Admin: the unused invites (without text).
    pub async fn list_invites(&self) -> Result<Vec<InviteInfo>, CoreError> {
        Ok(forward(self.client.list_invites().await)?
            .into_iter()
            .map(map::invite)
            .collect())
    }

    /// Admin: revokes an unused invite by its code.
    pub async fn revoke_invite(&self, code: String) -> Result<(), CoreError> {
        forward(self.client.revoke_invite(&code).await)
    }

    /// Admin: a new invite for `username` in place of the open one, whichever
    /// phone made that.
    pub async fn replace_invite(&self, username: String) -> Result<InviteInfo, CoreError> {
        Ok(map::invite(forward(
            self.client.replace_invite(&username).await,
        )?))
    }

    // --- invite-proof: who may invite, who waits, safety numbers ---

    /// The people whose invites let somebody in without the admin's phone; unset
    /// until a lobby admin confirmed them with `set_inviters`.
    pub fn inviters(&self) -> Result<Option<Vec<UserRef>>, CoreError> {
        Ok(forward(self.client.inviters())?.map(|people| people.iter().map(map::user).collect()))
    }

    /// The members whose app must update before the inviters can be confirmed.
    pub fn people_with_old_apps(&self) -> Result<Vec<UserRef>, CoreError> {
        Ok(forward(self.client.people_with_old_apps())?
            .iter()
            .map(map::user)
            .collect())
    }

    /// Lobby admin: confirms who may invite.
    pub async fn set_inviters(&self, people: Vec<UserRef>) -> Result<(), CoreError> {
        let people: Vec<UserId> = people.iter().map(map::user_id).collect();
        forward(self.client.set_inviters(&people).await)
    }

    /// Admin: the people nothing proves an invite for.
    pub fn waiting_people(&self) -> Result<Vec<WaitingPersonView>, CoreError> {
        Ok(forward(self.client.waiting_people())?
            .into_iter()
            .map(map::waiting_person)
            .collect())
    }

    /// Admin: turns a waiting person away.
    pub async fn refuse_waiting(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.refuse_waiting(&map::user_id(&user)).await)
    }

    /// The safety number of this user or of a person this device knows, as its
    /// groups of digits.
    pub fn safety_number(&self, user: UserRef) -> Result<Option<Vec<String>>, CoreError> {
        Ok(forward(self.client.safety_number(&map::user_id(&user)))?
            .map(|number| number.groups().map(str::to_owned).collect()))
    }

    /// Begins comparing the safety number of `user`. The positions of the groups
    /// to type for `confirm_typed`, counted from 0; unset after too many wrong
    /// entries, when only `confirm_whole` is left.
    pub async fn begin_comparison(&self, user: UserRef) -> Result<Option<Vec<i32>>, CoreError> {
        let comparison = forward(self.client.begin_comparison(&map::user_id(&user)).await)?;
        Ok(comparison
            .groups
            .map(|groups| groups.iter().map(|group| *group as i32).collect()))
    }

    /// Ends a comparison with the groups it asked for, in order. `true`: they
    /// match, and the person is let in or trusted.
    pub async fn confirm_typed(
        &self,
        user: UserRef,
        groups: Vec<String>,
    ) -> Result<bool, CoreError> {
        let groups = groups.try_into().map_err(|_| {
            CoreError::new(CoreErrorKind::InvalidPayload, "the wrong number of groups")
        })?;
        forward(
            self.client
                .confirm_typed(&map::user_id(&user), &groups)
                .await,
        )
    }

    /// Ends a comparison with the whole number.
    pub async fn confirm_whole(&self, user: UserRef, digits: String) -> Result<bool, CoreError> {
        forward(
            self.client
                .confirm_whole(&map::user_id(&user), &digits)
                .await,
        )
    }

    /// The admin whose lobby this device stays out of until their safety number
    /// was compared.
    pub fn held_admin(&self) -> Result<Option<UserRef>, CoreError> {
        Ok(forward(self.client.held_admin())?.as_ref().map(map::user))
    }

    /// The user does not recognise the held lobby's admin: stay out of it.
    pub async fn refuse_held_admin(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.refuse_held_admin(&map::user_id(&user)).await)
    }

    // --- invite-verified-identity: badges and the challenge flow ---

    /// Admin: a new invite for `username` carrying an agreed shared-secret
    /// `question`; the joiner answers with the agreed `answer` for the stronger
    /// shared-secret badge. The answer is kept on this device to verify the
    /// joiner's proof and never reaches the server; a too-weak answer is an
    /// error.
    pub async fn create_invite_with_challenge(
        &self,
        username: String,
        question: String,
        answer: String,
    ) -> Result<InviteInfo, CoreError> {
        Ok(map::invite(forward(
            self.client
                .create_invite_with_challenge(&username, &question, &answer)
                .await,
        )?))
    }

    /// Admin: the typeable "paper invite" fields for an invite `code` that
    /// creates `user` — relay address, user id, code and the short TLS pin
    /// fingerprint — to write down or read aloud.
    pub fn paper_invite(&self, code: String, user: UserRef) -> Result<PaperInvite, CoreError> {
        Ok(map::paper_invite(forward(
            self.client.paper_invite(&code, &map::user_id(&user)),
        )?))
    }

    /// Joiner: signs up from a typed paper invite (relay address, user id, code,
    /// short fingerprint). The server's TLS key must match the fingerprint —
    /// there is no trust-on-first-use. Returns the user id; call `start` next.
    pub async fn register_paper(
        &self,
        relay_address: String,
        user: UserRef,
        code: String,
        fingerprint: String,
    ) -> Result<UserRef, CoreError> {
        let user = forward(
            self.client
                .register_paper(&relay_address, &map::user_id(&user), &code, &fingerprint)
                .await,
        )?;
        Ok(map::user(&user))
    }

    /// Joiner: the agreed challenge question for this device's user, if its
    /// invite carried one.
    pub async fn challenge_question(&self) -> Result<Option<String>, CoreError> {
        forward(self.client.challenge_question().await)
    }

    /// Joiner: binds the agreed `answer` to this device's identity key and
    /// uploads the proof. A too-weak answer is an error.
    pub async fn answer_challenge(&self, answer: String) -> Result<(), CoreError> {
        forward(self.client.answer_challenge(&answer).await)
    }

    /// Admin: verifies `user`'s uploaded challenge proof against the agreed
    /// answer and, on success, mints the shared-secret badge.
    pub async fn verify_challenge(&self, user: UserRef) -> Result<ChallengeResult, CoreError> {
        Ok(map::challenge_result(forward(
            self.client.verify_challenge(&map::user_id(&user)).await,
        )?))
    }

    /// Admin: revokes `user`'s verified badge.
    pub async fn revoke_badge(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.revoke_badge(&map::user_id(&user)).await)
    }

    /// The verified-identity badge for `user`, re-derived now from the cached
    /// attestation and the current pinned keys.
    pub fn verified_state(&self, user: UserRef) -> Result<VerifiedStatus, CoreError> {
        Ok(map::verified_status(forward(
            self.client.verified_state(&map::user_id(&user)),
        )?))
    }

    /// Fetches and caches the stored attestations of `users` so their badges
    /// can be shown (the server cannot forge them).
    pub async fn refresh_attestations(&self, users: Vec<UserRef>) -> Result<(), CoreError> {
        let users: Vec<UserId> = users.iter().map(map::user_id).collect();
        forward(self.client.refresh_attestations(&users).await)
    }

    // --- Own devices and keys ---

    /// app-ui: Your devices. This user's devices as last listed, the device
    /// in use first, then the oldest. Works offline.
    pub fn own_devices(&self) -> Result<Vec<OwnDeviceView>, CoreError> {
        let devices = forward(self.client.own_devices())?;
        Ok(devices.iter().map(map::own_device).collect())
    }

    /// Asks the server for this user's devices, keeps the answer and returns it.
    pub async fn refresh_own_devices(&self) -> Result<Vec<OwnDeviceView>, CoreError> {
        let devices = forward(self.client.refresh_own_devices().await)?;
        Ok(devices.iter().map(map::own_device).collect())
    }

    /// read-state-sync: Device names stay between a user's own devices. The
    /// names this device knows, its own always included. Works offline.
    pub fn device_names(&self) -> Result<Vec<DeviceNameView>, CoreError> {
        Ok(forward(self.client.device_names())?
            .into_iter()
            .map(|(device, name)| DeviceNameView {
                device: map::hex(&device),
                name,
            })
            .collect())
    }

    /// Names one of this user's devices (hex id), offline as well.
    /// `InvalidDeviceName` for a name it cannot have.
    pub fn rename_device(&self, device: String, name: String) -> Result<(), CoreError> {
        let device = map::device_id(&device)?;
        forward(self.client.rename_device(&device, &name))
    }

    // --- Quiet devices (device-pause; a server admin's device) ---

    /// The quiet devices as last listed, without the dismissed ones. The core
    /// lists them anew on every connect and once a day. Works offline.
    pub fn quiet_devices(&self) -> Result<Vec<QuietUserView>, CoreError> {
        let users = forward(self.client.quiet_devices())?;
        Ok(users.iter().map(map::quiet_user).collect())
    }

    /// Hides a quiet device (hex id) until it was seen again and goes quiet
    /// anew. Works offline.
    pub fn dismiss_quiet_device(&self, device: String) -> Result<(), CoreError> {
        let device = map::device_id(&device)?;
        forward(self.client.dismiss_quiet_device(&device))
    }

    /// How many quiet devices the admin was not notified of yet, for the one
    /// notification.
    pub fn new_quiet_devices(&self) -> Result<u32, CoreError> {
        forward(self.client.new_quiet_devices())
    }

    /// The admin was notified of every quiet device, or is looking at the list.
    pub fn quiet_devices_announced(&self) -> Result<(), CoreError> {
        forward(self.client.quiet_devices_announced())
    }

    /// Sends a quiet device (hex id) of `user` one content-free wake.
    pub async fn nudge_device(
        &self,
        user: UserRef,
        device: String,
    ) -> Result<NudgeResult, CoreError> {
        let device = map::device_id(&device)?;
        let outcome = self
            .client
            .nudge_device(&map::user_id(&user), &device)
            .await;
        forward(outcome).map(map::nudge_result)
    }

    /// Revokes one device (hex id) of `user`: it leaves every group and cannot
    /// return.
    pub async fn evict_device(&self, user: UserRef, device: String) -> Result<(), CoreError> {
        let device = map::device_id(&device)?;
        forward(
            self.client
                .evict_device(&map::user_id(&user), &device)
                .await,
        )
    }

    /// Revokes another device of this user (hex id).
    pub async fn revoke_device(&self, device: String) -> Result<(), CoreError> {
        let device = map::device_id(&device)?;
        forward(self.client.revoke_device(&device).await)
    }

    /// account-deletion: User deletes their own account. Calls the self-service
    /// delete RPC and, on an OK response, wipes this device — the local store
    /// and the keystore keys — so the core returns to a no-account state and the
    /// app shows onboarding (account-deletion: The initiating device wipes
    /// itself on success). Wipes nothing on failure, and refuses on the admin's
    /// device (account-deletion: The admin cannot self-delete through the RPC).
    pub async fn delete_account(&self) -> Result<(), CoreError> {
        forward(self.client.delete_account().await)
    }

    /// client-runtime: Logout clears local state and returns to first-run.
    /// Best-effort self-revoke if connected, then wipes this device's keys and
    /// sealed store so the core returns to a no-account state and the app shows
    /// onboarding. Not an account deletion: the account and the user's other
    /// devices are untouched, and the device can rejoin later by linking from
    /// another of the user's devices.
    pub async fn logout(&self) -> Result<(), CoreError> {
        forward(self.client.logout().await)
    }

    /// app-ui: Log out this device. Whether this device holds the user identity
    /// key (the user's first device), so the app can guard logout of it.
    pub fn holds_identity_key(&self) -> Result<bool, CoreError> {
        forward(self.client.holds_identity_key())
    }

    /// The admin accepted `user`'s changed identity key (app-ui: Notices in
    /// the chat). `false` if no new key is pending.
    pub fn accept_identity_key(&self, user: UserRef) -> Result<bool, CoreError> {
        forward(self.client.accept_identity_key(&map::user_id(&user)))
    }

    /// The owner acknowledges `user`'s changed safety number (admin-recovery:
    /// Admin re-key forces peer re-trust): the re-trust prompt is cleared and
    /// the identity is verified again. On admin devices a key kept waiting is
    /// also accepted and the user re-added. `false` if nothing was pending.
    pub fn acknowledge_identity_key(&self, user: UserRef) -> Result<bool, CoreError> {
        forward(self.client.acknowledge_identity_key(&map::user_id(&user)))
    }

    /// The users whose safety number changed and await the owner's re-trust
    /// (admin-recovery: Admin re-key forces peer re-trust). The app shows a
    /// prompt for each and withholds the verified state until acknowledged.
    pub fn identity_retrust_pending(&self) -> Result<Vec<UserRef>, CoreError> {
        let users = forward(self.client.identity_retrust_pending())?;
        Ok(users.iter().map(map::user).collect())
    }

    // --- Messaging (app-ui: Chat screen, Profile and members) ---

    /// Sends a text message; returns its local id. Its status arrives as
    /// [`CoreEvent::SendStatus`].
    pub fn send_text(&self, text: String) -> Result<i64, CoreError> {
        Ok(forward(self.client.send_text(&text))?.0)
    }

    /// Sends a text message with `mentions` (UTF-16 ranges of `text`),
    /// answering the message with local id `reply_to` if set (message-content:
    /// Mentions; Replies); returns its local id.
    pub fn send_message(
        &self,
        text: String,
        mentions: Vec<MentionSpan>,
        reply_to: Option<i64>,
    ) -> Result<i64, CoreError> {
        let mentions = map::mentions(&text, &mentions)?;
        Ok(forward(
            self.client
                .send_message(&text, &mentions, reply_to.map(MessageId)),
        )?
        .0)
    }

    /// Sends a picked image (the file's bytes: JPEG, PNG, GIF or WebP) to the
    /// main group with an optional caption and `mentions` (UTF-16 ranges of
    /// the caption); returns its local id. The core makes the WebP and queues
    /// the message at once, connected or not, like a text; it uploads the
    /// picture and sends the message when it can (message-content: Image
    /// messages; client-runtime: Blob crypto and send order).
    pub async fn send_image(
        &self,
        picked: Vec<u8>,
        caption: Option<String>,
        mentions: Vec<MentionSpan>,
    ) -> Result<i64, CoreError> {
        self.send_image_in(0, picked, caption, mentions).await
    }

    /// [`Core::send_image`] in chat `chat_id`.
    pub async fn send_image_in(
        &self,
        chat_id: i64,
        picked: Vec<u8>,
        caption: Option<String>,
        mentions: Vec<MentionSpan>,
    ) -> Result<i64, CoreError> {
        let mentions = map::mentions(caption.as_deref().unwrap_or_default(), &mentions)?;
        Ok(forward(
            self.client
                .send_image_in(ChatId(chat_id), &picked, caption.as_deref(), &mentions)
                .await,
        )?
        .0)
    }

    /// Fetches `link` once, on this device, and returns the caption and picture
    /// its page offers for a new card; empty when it offers none
    /// (polaroid-cards: The link fills in the card). `InvalidCardLink` unless a
    /// card may carry the link.
    pub async fn card_from_link(&self, link: String) -> Result<CardDefaultsView, CoreError> {
        let defaults = forward(self.client.card_from_link(&link).await)?;
        Ok(map::card_defaults(&link, defaults))
    }

    /// Posts a polaroid card in the lobby (0) or the chat `chat_id`
    /// (polaroid-cards: Post a card in a channel); returns its local id. Every
    /// part is optional; with no `picture` the core draws a plain one.
    pub async fn send_card_in(
        &self,
        chat_id: i64,
        picture: Option<Vec<u8>>,
        caption: Option<String>,
        link: Option<String>,
        note: Option<String>,
    ) -> Result<i64, CoreError> {
        let draft = client::CardDraft {
            picture,
            caption,
            link,
            note,
        };
        Ok(forward(self.client.send_card_in(ChatId(chat_id), draft).await)?.0)
    }

    /// Sends a subject cutout as a sticker to chat `chat_id` (photo-sticker:
    /// Sticker is an image; Sticker styling and encode). `rgba` is the
    /// straight-alpha RGBA the platform's `SegmentationSource` produced
    /// (R,G,B,A byte order, row stride `width`×4, orientation applied,
    /// `width`×`height`×4 bytes). The core trims it, encodes WebP preserving the
    /// alpha and sends it down the unchanged image blob path; the native side
    /// encodes nothing and never sees the key. Queued at once like an image,
    /// connected or not. A sticker has no caption; `text` is drawn into the picture.
    /// Returns its local id.
    pub async fn send_sticker_in(
        &self,
        chat_id: i64,
        source: StickerSource,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        text: Option<StickerText>,
    ) -> Result<i64, CoreError> {
        let cutout = client::media::RgbaCutout {
            source: source.to_core(),
            width,
            height,
            pixels: rgba,
        };
        Ok(forward(
            self.client
                .send_sticker_in(ChatId(chat_id), cutout, text.map(StickerText::into_core))
                .await,
        )?
        .0)
    }

    /// Sends the frames of a clip as a video sticker to chat `chat_id`
    /// (video-sticker: Video sticker is an animated image): square, upright RGBA
    /// frames of `edge` pixels, back to back. The core encodes one animated WebP
    /// and sends it as an image. `sound` is the 16-bit WAV of the same part of the
    /// clip, when the user keeps it. Returns its local id.
    pub async fn send_video_sticker_in(
        &self,
        chat_id: i64,
        rgba: Vec<u8>,
        edge: u32,
        text: Option<StickerText>,
        sound: Option<Vec<u8>>,
    ) -> Result<i64, CoreError> {
        let frames = client::media::RgbaFrames { edge, pixels: rgba };
        Ok(forward(
            self.client
                .send_video_sticker_in(
                    ChatId(chat_id),
                    frames,
                    text.map(StickerText::into_core),
                    sound,
                )
                .await,
        )?
        .0)
    }

    /// The sound of video sticker message `id` as the path of a file for a player to
    /// open, or `None` when it has none on this device. The file stays in the core's
    /// media cache and is removed with the picture.
    pub async fn sticker_sound(&self, id: i64) -> Result<Option<String>, CoreError> {
        Ok(forward(self.client.sticker_sound(MessageId(id)).await)?.map(path_text))
    }

    /// The picture of image message `id` as WebP bytes: from this device's
    /// cache, else downloaded, decrypted and cached (client-runtime: Image
    /// download and cache). Fails with [`CoreErrorKind::MediaExpired`] when
    /// the server no longer has it.
    pub async fn download_image(&self, id: i64) -> Result<Vec<u8>, CoreError> {
        forward(self.client.download_image(MessageId(id)).await)
    }

    /// The picture of image message `id` if this device has it cached; never
    /// uses the network.
    pub async fn cached_image(&self, id: i64) -> Result<Option<Vec<u8>>, CoreError> {
        forward(self.client.cached_image(MessageId(id)).await)
    }

    /// Resends the picture of the own image message `id` as a new message
    /// with a new blob, when the first one expired (client-runtime: Expired
    /// media); returns the new message's local id.
    pub async fn resend_image(&self, id: i64) -> Result<i64, CoreError> {
        Ok(forward(self.client.resend_image(MessageId(id)).await)?.0)
    }

    /// Sends the picture or clip of message `id` into chat `chat_id` as a new
    /// message, whoever sent it (client-runtime: Forward media): downloaded first
    /// when it is not on this device, with its caption and no mention; returns
    /// the new message's local id.
    pub async fn forward_media(&self, id: i64, chat_id: i64) -> Result<i64, CoreError> {
        Ok(forward(
            self.client
                .forward_media(MessageId(id), ChatId(chat_id))
                .await,
        )?
        .0)
    }

    /// The picture of image message `id` as a file for the phone's gallery
    /// (client-runtime: Gallery copy of a picture), downloaded first when it is
    /// not on this device.
    pub async fn gallery_image(&self, id: i64) -> Result<GalleryImageView, CoreError> {
        Ok(map::gallery_image(forward(
            self.client.gallery_image(MessageId(id)).await,
        )?))
    }

    // --- Sticker library (sticker-library). A device-local store of saved
    // stickers; a saved sticker is an ordinary transparent image, so re-sending
    // one reuses the image path with no re-encode. Never uploaded. ---

    /// Saves a subject cutout to the device-local sticker library
    /// (sticker-library: Save a sticker). `rgba` is the straight-alpha RGBA the
    /// platform's `SegmentationSource` produced (as for [`Core::send_sticker_in`]);
    /// the core encodes the WebP and stores it. Returns its library id (the
    /// existing one if already saved). Fails with
    /// [`CoreErrorKind::StickerLibraryFull`] at the cap.
    pub async fn save_sticker_cutout(
        &self,
        source: StickerSource,
        rgba: Vec<u8>,
        width: u32,
        height: u32,
        text: Option<StickerText>,
    ) -> Result<i64, CoreError> {
        let cutout = client::media::RgbaCutout {
            source: source.to_core(),
            width,
            height,
            pixels: rgba,
        };
        forward(
            self.client
                .save_sticker_cutout(cutout, text.map(StickerText::into_core))
                .await,
        )
    }

    /// Saves the frames of a clip to the sticker library, as for
    /// [`Core::send_video_sticker_in`]. Returns its library id.
    pub async fn save_video_sticker(
        &self,
        rgba: Vec<u8>,
        edge: u32,
        text: Option<StickerText>,
        sound: Option<Vec<u8>>,
    ) -> Result<i64, CoreError> {
        let frames = client::media::RgbaFrames { edge, pixels: rgba };
        forward(
            self.client
                .save_video_sticker(frames, text.map(StickerText::into_core), sound)
                .await,
        )
    }

    /// Saves an image imported from the phone (JPEG, PNG, GIF or WebP file bytes)
    /// to the sticker library (sticker-library: Import or export a sticker). It is
    /// not run through the cutout: a picture without transparency gets round corners.
    /// Returns its library id.
    pub async fn save_sticker_imported(&self, image: Vec<u8>) -> Result<i64, CoreError> {
        forward(self.client.save_sticker_imported(&image).await)
    }

    /// Saves a copy of the received image message `id` to the sticker library
    /// (sticker-library: Save a sticker); the saved copy outlives the source
    /// message. Returns its library id.
    pub async fn save_sticker_from_message(&self, id: i64) -> Result<i64, CoreError> {
        forward(self.client.save_sticker_from_message(MessageId(id)).await)
    }

    /// The saved stickers, most-recent first (sticker-library: Saved sticker
    /// library). Fetch each sticker's WebP with [`Core::saved_sticker_image`].
    pub async fn saved_stickers(&self) -> Result<Vec<SavedStickerView>, CoreError> {
        let saved = forward(self.client.list_saved_stickers().await)?;
        Ok(saved.into_iter().map(map::saved_sticker).collect())
    }

    /// The encoded transparent WebP of saved sticker `id`, for display or export
    /// (sticker-library: Import or export a sticker).
    pub async fn saved_sticker_image(&self, id: i64) -> Result<Vec<u8>, CoreError> {
        forward(self.client.saved_sticker_webp(id).await)
    }

    /// Removes saved sticker `id` from the library (sticker-library: Manage your
    /// stickers). Messages already sent are untouched.
    pub async fn delete_saved_sticker(&self, id: i64) -> Result<(), CoreError> {
        forward(self.client.delete_saved_sticker(id).await)
    }

    /// Reorders the library to `ids`, front first (sticker-library: Manage your
    /// stickers). The app passes the full current order.
    pub async fn reorder_saved_stickers(&self, ids: Vec<i64>) -> Result<(), CoreError> {
        forward(self.client.reorder_saved_stickers(ids).await)
    }

    /// Sends saved sticker `id` into chat `chat_id` as an ordinary image, reusing
    /// its stored bytes with no re-encode (sticker-library: A saved sticker is
    /// still an ordinary image); returns the new message's local id.
    pub async fn send_saved_sticker_in(&self, chat_id: i64, id: i64) -> Result<i64, CoreError> {
        Ok(forward(self.client.send_saved_sticker_in(ChatId(chat_id), id).await)?.0)
    }

    /// Sends a recorded voice message to the main group; returns its local id.
    /// `wav` is the file the recorder wrote (16-bit PCM). The core makes the
    /// OGG/Opus mono clip and its waveform, refuses one over two minutes with
    /// [`CoreErrorKind::AudioTooLong`], and queues the message at once,
    /// connected or not, like an image (audio-messages: Recording and encoding).
    /// When `reply_to` is set, the voice message answers that message
    /// (message-content: Voice replies).
    pub async fn send_audio(&self, wav: Vec<u8>, reply_to: Option<i64>) -> Result<i64, CoreError> {
        self.send_audio_in(0, wav, reply_to).await
    }

    /// [`Core::send_audio`] in chat `chat_id`.
    pub async fn send_audio_in(
        &self,
        chat_id: i64,
        wav: Vec<u8>,
        reply_to: Option<i64>,
    ) -> Result<i64, CoreError> {
        Ok(forward(
            self.client
                .send_audio_in(ChatId(chat_id), &wav, reply_to.map(MessageId))
                .await,
        )?
        .0)
    }

    /// The path of voice message `id`'s clip, an OGG/Opus file in the core's
    /// media cache for a player to open: from the cache, else downloaded,
    /// decrypted and cached (client-runtime: Image download and cache). Dart
    /// never copies or keeps the file. Fails with
    /// [`CoreErrorKind::MediaExpired`] when the server no longer has it.
    pub async fn download_audio(&self, id: i64) -> Result<String, CoreError> {
        Ok(path_text(forward(
            self.client.download_audio(MessageId(id)).await,
        )?))
    }

    /// The path of voice message `id`'s clip if this device has it cached;
    /// never uses the network.
    pub async fn cached_audio(&self, id: i64) -> Result<Option<String>, CoreError> {
        Ok(forward(self.client.cached_audio(MessageId(id)).await)?.map(path_text))
    }

    /// Resends the clip of the own voice message `id` as a new message with a
    /// new blob, when the first one expired (client-runtime: Expired media);
    /// returns the new message's local id.
    pub async fn resend_audio(&self, id: i64) -> Result<i64, CoreError> {
        Ok(forward(self.client.resend_audio(MessageId(id)).await)?.0)
    }

    /// Sends a video to the main group; returns its local id.
    /// [`Core::send_video_in`] in the main group.
    #[allow(clippy::too_many_arguments)]
    pub async fn send_video(
        &self,
        mp4: Vec<u8>,
        duration_ms: u32,
        width: u32,
        height: u32,
        first_frame_rgba: Vec<u8>,
        frame_width: u32,
        frame_height: u32,
        caption: Option<String>,
        mentions: Vec<MentionSpan>,
    ) -> Result<i64, CoreError> {
        self.send_video_in(
            0,
            mp4,
            duration_ms,
            width,
            height,
            first_frame_rgba,
            frame_width,
            frame_height,
            caption,
            mentions,
        )
        .await
    }

    /// Sends a video to chat `chat_id`; returns its local id. `mp4` is the
    /// already-normalized clip the app's native plugin produced (H.264/MP4 at the
    /// 480p/~1 Mbps target, ≤ 30 s); the core does only the blob crypto
    /// (video-messages: Video normalization in a native plugin).
    /// `first_frame_rgba` (RGBA, `frame_width` x `frame_height`) is the first
    /// frame the core turns into the body's ThumbHash — pass an empty list for no
    /// blur. The core refuses a clip over 30 s with
    /// [`CoreErrorKind::VideoTooLong`], one whose encrypted blob exceeds the
    /// server's advertised cap with [`CoreErrorKind::VideoTooLarge`], and
    /// non-MP4 bytes with [`CoreErrorKind::NotAVideo`]; otherwise it queues the
    /// message at once, connected or not, and uploads then sends it like an image.
    #[allow(clippy::too_many_arguments)]
    pub async fn send_video_in(
        &self,
        chat_id: i64,
        mp4: Vec<u8>,
        duration_ms: u32,
        width: u32,
        height: u32,
        first_frame_rgba: Vec<u8>,
        frame_width: u32,
        frame_height: u32,
        caption: Option<String>,
        mentions: Vec<MentionSpan>,
    ) -> Result<i64, CoreError> {
        // desktop-macos: the macOS client withholds the outbound video path in
        // v1 (no desktop transcode). Refuse in the core so the invariant holds
        // even if a UI control slips through; receiving/playing is unaffected.
        if self.desktop.load(Ordering::Relaxed) {
            return Err(CoreError::new(
                CoreErrorKind::VideoUnsupported,
                "video send is not available on the desktop client",
            ));
        }
        let mentions = map::mentions(caption.as_deref().unwrap_or_default(), &mentions)?;
        Ok(forward(
            self.client
                .send_video_in(
                    ChatId(chat_id),
                    &mp4,
                    duration_ms,
                    width,
                    height,
                    &first_frame_rgba,
                    frame_width,
                    frame_height,
                    caption.as_deref(),
                    &mentions,
                )
                .await,
        )?
        .0)
    }

    /// The path of video message `id`'s clip, an MP4 file in the core's media
    /// cache for a player to open: from the cache, else downloaded, decrypted and
    /// cached (client-runtime: Image download and cache). Dart never copies or
    /// keeps the file. Fails with [`CoreErrorKind::MediaExpired`] when the server
    /// no longer has it.
    pub async fn download_video(&self, id: i64) -> Result<String, CoreError> {
        Ok(path_text(forward(
            self.client.download_video(MessageId(id)).await,
        )?))
    }

    /// The path of video message `id`'s clip if this device has it cached; never
    /// uses the network.
    pub async fn cached_video(&self, id: i64) -> Result<Option<String>, CoreError> {
        Ok(forward(self.client.cached_video(MessageId(id)).await)?.map(path_text))
    }

    /// Resends the clip of the own video message `id` as a new message with a new
    /// blob, when the first one expired (client-runtime: Expired media); returns
    /// the new message's local id.
    pub async fn resend_video(&self, id: i64) -> Result<i64, CoreError> {
        Ok(forward(self.client.resend_video(MessageId(id)).await)?.0)
    }

    /// The local ids of messages whose mention of this user is not seen yet,
    /// in chat order (client-runtime: Unseen mentions).
    pub fn unseen_mentions(&self) -> Result<Vec<i64>, CoreError> {
        Ok(forward(self.client.unseen_mentions())?
            .into_iter()
            .map(|id| id.0)
            .collect())
    }

    /// Marks the mention in message `id` seen; `false` if none was unseen.
    pub fn mark_mention_seen(&self, id: i64) -> Result<bool, CoreError> {
        forward(self.client.mark_mention_seen(MessageId(id)))
    }

    /// Sets this user's display name and "about" text for every member.
    pub fn set_profile(
        &self,
        display_name: Option<String>,
        about: Option<String>,
    ) -> Result<i64, CoreError> {
        Ok(forward(
            self.client
                .set_profile(display_name.as_deref(), about.as_deref()),
        )?
        .0)
    }

    /// The user's pet as the core derives it from activity (change
    /// `activity-pet-health`); `app_active` is whether the app is in the
    /// foreground. The app polls this to paint the Pet card.
    pub fn pet_state(&self, app_active: bool) -> Result<PetView, CoreError> {
        Ok(map::pet_view(forward(self.client.pet_state(app_active))?))
    }

    /// Picks the user's pet, once, until it dies: its species and a name.
    pub fn pick_pet(&self, species: PetSpecies, name: String) -> Result<(), CoreError> {
        forward(self.client.pick_pet(map::pet_species(species), &name))
    }

    /// Whether pet nudges are on (off until the user turns them on).
    pub fn pet_notifications(&self) -> Result<bool, CoreError> {
        forward(self.client.pet_notifications())
    }

    /// Turns pet nudges on or off.
    pub fn set_pet_notifications(&self, on: bool) -> Result<(), CoreError> {
        forward(self.client.set_pet_notifications(on))
    }

    /// Whether other members may see this user's pet's mood (off until the user
    /// turns it on).
    pub fn pet_sharing(&self) -> Result<bool, CoreError> {
        forward(self.client.pet_sharing())
    }

    /// Turns pet sharing on or off for every member.
    pub fn set_pet_sharing(&self, on: bool) -> Result<(), CoreError> {
        forward(self.client.set_pet_sharing(on))
    }

    /// no-games: whether this user turned games off (games are on by default).
    pub fn games_off(&self) -> Result<bool, CoreError> {
        forward(self.client.games_off())
    }

    /// no-games: whether `user` has games off, so the app leaves them out of
    /// game pickers and disables "start a game" in a DM with them.
    pub fn user_games_off(&self, user: UserRef) -> Result<bool, CoreError> {
        forward(self.client.user_games_off(&map::user_id(&user)))
    }

    /// vyrds-games: whether the server offers `game`: it names a referee that
    /// plays it. The Games screen lists only these.
    pub fn game_offered(&self, game: GameName) -> Result<bool, CoreError> {
        forward(self.client.game_offered(map::game_switch(game)))
    }

    /// no-games: whether this user plays `game`. Pipopipette is on until the
    /// user turns it off; Vyrds is off until they turn it on.
    pub fn plays(&self, game: GameName) -> Result<bool, CoreError> {
        forward(self.client.plays(map::game_switch(game)))
    }

    /// no-games: whether `user` plays `game`, so the app offers only those
    /// who do in that game's picker.
    pub fn user_plays(&self, user: UserRef, game: GameName) -> Result<bool, CoreError> {
        forward(
            self.client
                .user_plays(&map::user_id(&user), map::game_switch(game)),
        )
    }

    /// no-games: turns one game on or off and tells every member through the
    /// lobby. Turning Pipopipette off resigns its unfinished games first;
    /// turning the last game off is refused while the user administers a game
    /// group.
    pub fn set_game_on(&self, game: GameName, on: bool) -> Result<(), CoreError> {
        forward(self.client.set_game_on(map::game_switch(game), on))
    }

    /// no-games: the unfinished games turning games off resigns, for the
    /// confirmation.
    pub fn unfinished_games(&self) -> Result<Vec<UnfinishedGameView>, CoreError> {
        Ok(forward(self.client.unfinished_games())?
            .into_iter()
            .map(|(chat, game_id)| UnfinishedGameView {
                chat_id: chat.0,
                game_id: game_id.to_vec(),
            })
            .collect())
    }

    /// no-games: the names of the game groups this user administers; while
    /// there are any, games cannot be turned off.
    pub fn game_groups_administered(&self) -> Result<Vec<String>, CoreError> {
        forward(self.client.game_groups_administered())
    }

    /// no-games: turns games off (resigning every unfinished game first) or
    /// back on, and tells every member through the lobby.
    pub fn set_games_off(&self, off: bool) -> Result<(), CoreError> {
        forward(self.client.set_games_off(off))
    }

    /// When the pet starts reading hungry from inactivity, in Unix
    /// milliseconds, for the app to schedule a nudge; unset before the first
    /// connect.
    pub fn pet_hungry_at_ms(&self) -> Result<Option<i64>, CoreError> {
        Ok(forward(self.client.pet_hungry_at())?.map(client::clock::unix_millis))
    }

    /// The newest `limit` messages, oldest first.
    pub fn history(&self, limit: u32) -> Result<Vec<ChatMessage>, CoreError> {
        Ok(forward(self.client.history(limit as usize))?
            .into_iter()
            .map(map::message)
            .collect())
    }

    /// Whether any own message is still sending (client-runtime: Unsent messages
    /// query). The app asks it when it goes to the background.
    pub fn has_unsent(&self) -> Result<bool, CoreError> {
        forward(self.client.has_unsent())
    }

    /// One message by local id.
    pub fn message(&self, id: i64) -> Result<Option<ChatMessage>, CoreError> {
        Ok(forward(self.client.message(MessageId(id)))?.map(map::message))
    }

    /// `user`'s profile.
    pub fn profile(&self, user: UserRef) -> Result<ProfileInfo, CoreError> {
        let profile = forward(self.client.profile(&map::user_id(&user)))?;
        Ok(ProfileInfo {
            display_name: profile.display_name,
            about: profile.about,
            pet: profile.pet.map(map::member_pet),
        })
    }

    /// How to show `user`: "Ali (alice)", or the username alone.
    pub fn display_name(&self, user: UserRef) -> Result<String, CoreError> {
        forward(self.client.display_name(&map::user_id(&user)))
    }

    /// The group's member devices.
    pub fn members(&self) -> Result<Vec<MemberDevice>, CoreError> {
        Ok(forward(self.client.members())?
            .iter()
            .map(map::member)
            .collect())
    }

    /// The admin's user, as the group names it (visible to every member);
    /// unset before this device is in the group.
    pub fn admin_user(&self) -> Result<Option<UserRef>, CoreError> {
        Ok(forward(self.client.admin_user())?.as_ref().map(map::user))
    }

    /// The group's epoch on this device, once in the group.
    pub fn epoch(&self) -> Result<Option<u64>, CoreError> {
        forward(self.client.epoch())
    }

    // --- Chats (direct-messages; app-ui: Chat list, change `dms`) ---

    /// Whether the server knows DMs: the app offers "Message" only then.
    pub fn dms_available(&self) -> bool {
        self.client.dms_available()
    }

    /// Whether the server knows named groups: the app offers "Create group"
    /// only then.
    pub fn named_groups_available(&self) -> bool {
        self.client.named_groups_available()
    }

    /// Admin: creates a named group with `name` and adds `members`; its chat
    /// id. The adds finish in the background (a chats-changed event follows).
    pub async fn create_named_group(
        &self,
        name: Option<String>,
        members: Vec<UserRef>,
    ) -> Result<i64, CoreError> {
        let members: Vec<_> = members.iter().map(map::user_id).collect();
        Ok(forward(
            self.client
                .create_named_group(name.as_deref(), &members)
                .await,
        )?
        .0)
    }

    /// This user's game push choice, as this device holds it.
    pub fn game_push_setting(&self) -> Result<GamePushSetting, CoreError> {
        Ok(map::game_push_setting(forward(
            self.client.game_push_setting(),
        )?))
    }

    /// Sets the game push choice; every refereed game group gets a new
    /// registration. Never sent to the chat server.
    pub fn set_game_push_setting(&self, setting: GamePushSetting) -> Result<(), CoreError> {
        forward(
            self.client
                .set_game_push_setting(map::to_game_push_setting(setting)),
        )
    }

    /// service-accounts: Clients learn the account class with the identity
    /// key. `user`'s pinned class; one not pinned yet is a user.
    pub fn account_class(&self, user: UserRef) -> Result<AccountClassView, CoreError> {
        Ok(map::account_class(forward(
            self.client.account_class(&map::user_id(&user)),
        )?))
    }

    /// service-accounts: The server offers one referee to its clients. The
    /// referee the server named, if it is on another server.
    pub fn offered_referee(&self) -> Result<Option<UserRef>, CoreError> {
        Ok(forward(self.client.offered_referee())?
            .as_ref()
            .map(map::user))
    }

    /// service-accounts: Service accounts are never listed. The referee of the
    /// games in `chat_id` (a chat, or its game group), shown only as "Referee"
    /// with the referee mark.
    pub fn game_referee(&self, chat_id: i64) -> Result<Option<UserRef>, CoreError> {
        Ok(forward(self.client.game_referee(ChatId(chat_id)))?
            .as_ref()
            .map(map::user))
    }

    /// hidden-game-groups: Games need the server's referee. Whether the server
    /// offers games; the app hides every game surface while it does not.
    pub fn games_offered(&self) -> Result<bool, CoreError> {
        forward(self.client.games_offered())
    }

    /// channels: Games in a channel. Whether the server offers games and takes
    /// them in channels too; the app offers no game in a channel while not.
    pub fn channel_games_offered(&self) -> Result<bool, CoreError> {
        forward(self.client.channel_games_offered())
    }

    /// hidden-game-groups: the chat a hidden game group belongs to, or `None`
    /// for a chat that is not one or has no valid parent link.
    pub fn game_group_parent(&self, chat_id: i64) -> Result<Option<i64>, CoreError> {
        Ok(forward(self.client.game_group_parent(ChatId(chat_id)))?.map(|chat| chat.0))
    }

    /// hidden-game-groups: Games in a chat are played in its hidden game group.
    /// Where own games in `chat_id` stand with its hidden game group: the app
    /// shows "Setting up game…" or "Couldn't set up the game".
    pub fn game_setup(&self, chat_id: i64) -> Result<GameSetupView, CoreError> {
        Ok(map::game_setup(forward(
            self.client.game_setup(ChatId(chat_id)),
        )?))
    }

    /// hidden-game-groups: queues the own games in `chat_id` that failed to set
    /// up again, with a fresh wait.
    pub fn retry_game_setup(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.retry_game_setup(ChatId(chat_id)))
    }

    /// hidden-game-groups: drops the own games in `chat_id` that failed to set
    /// up; they were never sent.
    pub fn dismiss_game_setup(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.dismiss_game_setup(ChatId(chat_id)))
    }

    /// The chat of a wire group id (a game push's), or `None` for an unknown
    /// group: a game push tap opens it.
    pub fn chat_for_group_id(&self, group_id: Vec<u8>) -> Result<Option<i64>, CoreError> {
        Ok(forward(self.client.chat_for_group_id(&group_id))?.map(|chat| chat.0))
    }

    /// Admin: adds all of `user`'s devices to the named group `chat_id`.
    pub async fn add_to_group(&self, chat_id: i64, user: UserRef) -> Result<(), CoreError> {
        forward(
            self.client
                .add_to_group(ChatId(chat_id), &map::user_id(&user))
                .await,
        )
    }

    /// Admin: removes `user` from the named group `chat_id` (not from the lobby).
    pub async fn remove_from_group(&self, chat_id: i64, user: UserRef) -> Result<(), CoreError> {
        forward(
            self.client
                .remove_from_group(ChatId(chat_id), &map::user_id(&user))
                .await,
        )
    }

    /// admin-roles: the admins of the lobby (`chat_id` 0) or named group
    /// `chat_id`, sorted; empty for a DM.
    pub fn group_admins(&self, chat_id: i64) -> Result<Vec<UserRef>, CoreError> {
        Ok(forward(self.client.group_admins(ChatId(chat_id)))?
            .iter()
            .map(map::user)
            .collect())
    }

    /// Whether this user is an admin of the lobby or named group `chat_id`.
    pub fn is_group_admin(&self, chat_id: i64) -> Result<bool, CoreError> {
        forward(self.client.is_group_admin(ChatId(chat_id)))
    }

    /// A group admin sets the admin set of the lobby or named group `chat_id`
    /// (promote and demote group-admins). `MemberAppTooOld` when a member's
    /// app must update first.
    pub async fn set_group_admins(
        &self,
        chat_id: i64,
        admins: Vec<UserRef>,
    ) -> Result<(), CoreError> {
        let admins: Vec<_> = admins.iter().map(map::user_id).collect();
        forward(self.client.set_group_admins(ChatId(chat_id), &admins).await)
    }

    /// Whether this user is a server-admin (the owner always is).
    pub fn is_server_admin(&self) -> Result<bool, CoreError> {
        forward(self.client.is_server_admin())
    }

    /// The owner makes `user` a server-admin; no group changes.
    pub async fn promote_server_admin(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.promote_server_admin(&map::user_id(&user)).await)
    }

    /// The owner takes `user`'s server-admin role.
    pub async fn demote_server_admin(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.demote_server_admin(&map::user_id(&user)).await)
    }

    /// The owner and the promoted server-admins.
    pub async fn list_server_admins(&self) -> Result<ServerAdminsInfo, CoreError> {
        let listed = forward(self.client.list_server_admins().await)?;
        Ok(ServerAdminsInfo {
            owner: map::user(&listed.owner),
            server_admins: listed.server_admins.iter().map(map::user).collect(),
        })
    }

    /// Admin: sets the name of the named group `chat_id` for every member.
    pub fn rename_group(&self, chat_id: i64, name: String) -> Result<i64, CoreError> {
        Ok(forward(self.client.rename_group(ChatId(chat_id), &name))?.0)
    }

    /// app-shell: Bottom navigation. Whether the app shows Channels: this device
    /// has the channels group, or is an admin's that can create the first one.
    pub fn shows_channels(&self) -> Result<bool, CoreError> {
        forward(self.client.shows_channels())
    }

    /// The Channels list: every live channel by name, joined or not, plus
    /// archived ones still joined.
    pub fn channels(&self) -> Result<Vec<ChannelInfo>, CoreError> {
        Ok(forward(self.client.channels())?
            .into_iter()
            .map(map::channel)
            .collect())
    }

    /// Every channel the directory has named, archived ones included: what a
    /// channel mention can open.
    pub fn known_channels(&self) -> Result<Vec<ChannelInfo>, CoreError> {
        Ok(forward(self.client.known_channels())?
            .into_iter()
            .map(map::channel)
            .collect())
    }

    /// app-shell: A new channel shows a dot. Whether there is a channel the user
    /// neither joined nor has had in view.
    pub fn has_unseen_channel(&self) -> Result<bool, CoreError> {
        forward(self.client.has_unseen_channel())
    }

    /// The user has the Channels list in view; kept on this device only.
    pub fn mark_channels_seen(&self) -> Result<(), CoreError> {
        forward(self.client.mark_channels_seen())
    }

    /// Admin: creates the channel `name` (without `#`) and joins it; its chat
    /// id.
    pub async fn create_channel(&self, name: String) -> Result<i64, CoreError> {
        Ok(forward(self.client.create_channel(&name).await)?.0)
    }

    /// Admin: archives the channel `chat_id` for everyone: read-only, history
    /// kept.
    pub async fn archive_channel(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.archive_channel(ChatId(chat_id)).await)
    }

    /// Joins the channel `chat_id`: it shows in the chat list and notifies.
    pub async fn join_channel(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.join_channel(ChatId(chat_id)).await)
    }

    /// Leaves the channel `chat_id`: out of the chat list, no notifications;
    /// still readable from the Channels list.
    pub async fn leave_channel(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.leave_channel(ChatId(chat_id)).await)
    }

    /// Admin: closes the named group `chat_id`; it becomes read-only.
    pub async fn close_group(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.close_group(ChatId(chat_id)).await)
    }

    /// Removes the closed DM `chat_id` (its peer was removed from the server):
    /// tells the server, then deletes the chat and its messages here; the
    /// user's other devices follow on their next connect. `NoSuchChat` unless it
    /// is a closed DM; nothing is deleted if the server call fails.
    pub async fn remove_closed_dm(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.remove_closed_dm(ChatId(chat_id)).await)
    }

    /// Removes the closed named group `chat_id` (the admin closed it): tells the
    /// server, then deletes the group and its messages here; the user's other
    /// devices follow on their next connect. `NoSuchChat` unless it is a closed
    /// named group; nothing is deleted if the server call fails.
    pub async fn remove_closed_group(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.remove_closed_group(ChatId(chat_id)).await)
    }

    /// Mutes or unmutes the conversation `chat_id` (notification-prefs: Mute a
    /// conversation): tells the server, then records it here and on the user's
    /// other devices. A muted conversation raises no wake push and no in-app
    /// notification while its messages still arrive. Fails (leaving it unmuted)
    /// if the server does not support it or is unreachable.
    pub async fn set_conversation_muted(&self, chat_id: i64, muted: bool) -> Result<(), CoreError> {
        forward(
            self.client
                .set_mute_pref(MuteTarget::Conversation(ChatId(chat_id)), muted)
                .await,
        )
    }

    /// Turns whole-app mute on or off (notification-prefs: Mute the whole app):
    /// while on, every conversation is silenced, overriding the per-conversation
    /// mutes.
    pub async fn set_app_muted(&self, muted: bool) -> Result<(), CoreError> {
        forward(self.client.set_mute_pref(MuteTarget::Global, muted).await)
    }

    /// Whether whole-app mute is on (notification-prefs: Mute the whole app).
    pub fn app_muted(&self) -> Result<bool, CoreError> {
        Ok(forward(self.client.mute_prefs())?.muted_all)
    }

    // --- Local notifications (change `smarter-notifications`) ---

    /// What to show as notifications right now (local-notifications: The device
    /// builds the notification locally): per conversation with unread messages
    /// its type and unread count, plus pending admin-events. Metadata only: it
    /// holds no sender, body or caption. Call it after the core has caught up;
    /// it is recomputed from the unread state each time, so a repeated or
    /// missed wake never changes the count.
    pub fn notification_summary(&self) -> Result<NotificationSummaryView, CoreError> {
        Ok(map::notification_summary(forward(
            self.client.notification_summary(),
        )?))
    }

    /// Forgets the pending admin-events up to `up_to` (the largest id the app
    /// notified for, or the user is looking at the app).
    pub fn clear_admin_events(&self, up_to: i64) -> Result<(), CoreError> {
        forward(self.client.clear_admin_events(up_to))
    }

    /// Marks each given game-over as seen, so the summary leaves it out from
    /// then on (local-notifications: Game over raises a first-person
    /// notification). The app calls it after showing a game-over notification,
    /// or when the user is in the app.
    pub fn clear_game_notifications(
        &self,
        games: Vec<GameNotificationRef>,
    ) -> Result<(), CoreError> {
        let refs = games
            .into_iter()
            .map(|g| Ok((ChatId(g.chat_id), map::game_id(&g.game_id)?)))
            .collect::<Result<Vec<_>, CoreError>>()?;
        forward(self.client.clear_game_notifications(&refs))
    }

    // --- Moderation (block + report; change `report-and-block`) ---

    /// Blocks `user` on this device (moderation: Block a user): the display and
    /// notification paths skip their messages and DM. Local only — no RPC, no
    /// server marker, no sync to the user's other devices.
    pub fn block_user(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.block_user(&map::user_id(&user)))
    }

    /// Unblocks `user` on this device; their messages and DM are shown again.
    pub fn unblock_user(&self, user: UserRef) -> Result<(), CoreError> {
        forward(self.client.unblock_user(&map::user_id(&user)))
    }

    /// Whether this device has blocked `user`.
    pub fn is_blocked(&self, user: UserRef) -> Result<bool, CoreError> {
        forward(self.client.is_blocked(&map::user_id(&user)))
    }

    /// The users this device has blocked.
    pub fn blocked_users(&self) -> Result<Vec<UserRef>, CoreError> {
        Ok(forward(self.client.blocked_users())?
            .iter()
            .map(map::user)
            .collect())
    }

    /// Reports message `id` to the admin (moderation: Report a message; Report a
    /// DM message): a group/lobby message is referenced, a DM message quoted.
    pub async fn report_message(&self, id: i64, reason: String) -> Result<(), CoreError> {
        forward(
            self.client
                .report(ReportTarget::Message(MessageId(id)), &reason)
                .await,
        )
    }

    /// Reports `user` to the admin (moderation: Report a user).
    pub async fn report_user(&self, user: UserRef, reason: String) -> Result<(), CoreError> {
        forward(
            self.client
                .report(ReportTarget::User(map::user_id(&user)), &reason)
                .await,
        )
    }

    /// Parses a report `Content.Text` the admin received (moderation: The admin
    /// sees reports), or `None` for an ordinary message.
    pub fn parse_report(&self, text: String) -> Option<ReportView> {
        self.client
            .parse_report(&text)
            .as_ref()
            .map(map::report_view)
    }

    /// manual-presence: Setting your status. Sets this user's own manual flag —
    /// `true` for Online, `false` for Offline — recording it on this device and
    /// sending it to the server (now if connected, else on the next connect). The
    /// server distributes it to everyone who shares a conversation with this user.
    pub fn set_presence(&self, online: bool) -> Result<(), CoreError> {
        let status = if online {
            Presence::Online
        } else {
            Presence::Offline
        };
        forward(self.client.set_presence(status))
    }

    /// This user's own manual presence flag (manual-presence: Manual status,
    /// never inferred).
    pub fn my_presence(&self) -> Result<PresenceStatus, CoreError> {
        Ok(map::presence(forward(self.client.my_presence())?))
    }

    /// The manual presence flag this device last learned for `user`, or `Unknown`
    /// when it has learned none — the app then shows no dot (manual-presence:
    /// Presence indicator on avatars).
    pub fn presence_of(&self, user: UserRef) -> Result<PresenceStatus, CoreError> {
        let user = UserId::new(user.username, user.server_id);
        Ok(map::presence_opt(forward(self.client.presence_of(&user))?))
    }

    /// The member devices of the named group `chat_id`.
    pub fn group_members(&self, chat_id: i64) -> Result<Vec<MemberDevice>, CoreError> {
        Ok(forward(self.client.group_members(ChatId(chat_id)))?
            .iter()
            .map(map::member)
            .collect())
    }

    /// The chats: the lobby first, then named groups and DMs, newest first,
    /// closed last.
    pub fn chats(&self) -> Result<Vec<ChatSummary>, CoreError> {
        Ok(forward(self.client.chats())?
            .into_iter()
            .map(map::chat)
            .collect())
    }

    /// The open DM with `user`, opened first if there is none; its chat id.
    pub async fn open_dm(&self, user: UserRef) -> Result<i64, CoreError> {
        Ok(forward(self.client.open_dm(&map::user_id(&user)).await)?.0)
    }

    /// The newest `limit` messages of chat `chat_id`, oldest first.
    pub fn history_in(&self, chat_id: i64, limit: u32) -> Result<Vec<ChatMessage>, CoreError> {
        Ok(
            forward(self.client.history_in(ChatId(chat_id), limit as usize))?
                .into_iter()
                .map(map::message)
                .collect(),
        )
    }

    /// [`Core::send_message`] in chat `chat_id`.
    pub fn send_message_in(
        &self,
        chat_id: i64,
        text: String,
        mentions: Vec<MentionSpan>,
        reply_to: Option<i64>,
    ) -> Result<i64, CoreError> {
        let mentions = map::mentions(&text, &mentions)?;
        Ok(forward(self.client.send_message_in(
            ChatId(chat_id),
            &text,
            &mentions,
            reply_to.map(MessageId),
        ))?
        .0)
    }

    /// message-deletion: Who may delete. Deletes the stored chat message `id`
    /// in chat `chat_id` for everyone: an admin may delete any message in the
    /// lobby or a named group, and in a DM a user may delete their own. Returns
    /// the local id of the queued delete.
    pub fn delete_message(&self, chat_id: i64, id: i64) -> Result<i64, CoreError> {
        Ok(forward(self.client.delete_message(ChatId(chat_id), MessageId(id)))?.0)
    }

    /// pet-reactions: React with a pet pose. Reacts to message `id` of chat
    /// `chat_id`; the pose the user already has there removes it.
    pub fn react(&self, chat_id: i64, id: i64, pose: ReactionPose) -> Result<(), CoreError> {
        forward(
            self.client
                .react(ChatId(chat_id), MessageId(id), map::reaction_pose(pose)),
        )
    }

    /// [`Core::unseen_mentions`] in chat `chat_id`.
    pub fn unseen_mentions_in(&self, chat_id: i64) -> Result<Vec<i64>, CoreError> {
        Ok(forward(self.client.unseen_mentions_in(ChatId(chat_id)))?
            .into_iter()
            .map(|id| id.0)
            .collect())
    }

    /// The user has seen chat `chat_id` up to its newest message.
    pub fn mark_chat_read(&self, chat_id: i64) -> Result<(), CoreError> {
        forward(self.client.mark_chat_read(ChatId(chat_id)))
    }

    /// The read mark of chat `chat_id`: the local id of the newest message
    /// read last, or 0 when it was never read. The app reads it when a chat
    /// opens to place the "New messages" divider (app-ui: Unread divider).
    pub fn chat_read_mark(&self, chat_id: i64) -> Result<i64, CoreError> {
        Ok(forward(self.client.read_mark(ChatId(chat_id)))?.0)
    }
}
