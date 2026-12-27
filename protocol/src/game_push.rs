//! game-push: the referee's per-device sealed game pushes (change
//! `referee-game-push`): the capability gate, labels, sizes, timings and the pure
//! rules the device core and the referee share.

use std::time::{Duration, SystemTime};

pub use crate::group_membership::GAME_PUSH_CAPABILITY;
pub use crate::push_notifier::{
    SEALED_FALLBACK_TEXT, SEALED_PUSH_CIPHERTEXT_BYTES, SEALED_PUSH_KID_BYTES,
};

/// The HPKE `info` label of a sealed registration (Devices register sealed to the
/// referee); [`registration_info`] frames it with the binding.
pub const GAME_PUSH_REG_LABEL: &[u8] = b"vyajena.v1 game-push-registration";

/// The AEAD label of a sealed game push; the AAD is this label ‖ `kid` (The game
/// push payload is sealed per device).
pub const GAME_PUSH_AEAD_LABEL: &[u8] = b"vyajena.v1 game-push";

/// Every registration plaintext is padded to this many bytes (a u16 length, the
/// encoded `GamePushRegistration`, zero fill), so all registrations have one size.
pub const GAME_PUSH_REG_PADDED_BYTES: usize = 1024;

/// Every game push plaintext is padded to this many bytes (a u16 length, the
/// encoded `GamePushBody`, zero fill).
pub const GAME_PUSH_BODY_PADDED_BYTES: usize = 256;

/// The AEAD nonce length (ChaCha20-Poly1305).
pub const GAME_PUSH_NONCE_BYTES: usize = 12;

/// The AEAD tag length (ChaCha20-Poly1305).
pub const GAME_PUSH_TAG_BYTES: usize = 16;

/// A device's game push key length (ChaCha20-Poly1305).
pub const GAME_PUSH_KEY_BYTES: usize = 32;

/// The referee's HPKE key id length (`RefereeHello.key_id`).
pub const REFEREE_KEY_ID_BYTES: usize = 8;

/// The X25519 public key length (`RefereeHello.public_key`).
pub const REFEREE_PUBLIC_KEY_BYTES: usize = 32;

/// The most bytes of a room name in a game push; longer names are cut at a char
/// boundary ([`cut_room_name`]).
pub const MAX_ROOM_NAME_BYTES: usize = 64;

/// The shortest gap between two `MOVE` pushes to one device for one group
/// (The referee pushes only what each player chose); later moves in the window
/// replace earlier ones and go out at its end.
pub const GAME_MOVE_PUSH_MIN_INTERVAL: Duration = Duration::from_secs(10);

/// How long the referee retries a `YOUR_TURN` or `GAME_OVER` push before it
/// drops it (Referee retries only turn pushes).
pub const GAME_PUSH_RETRY_WINDOW: Duration = Duration::from_secs(10 * 60);

/// The first retry delay; it doubles up to [`GAME_PUSH_RETRY_MAX_DELAY`].
pub const GAME_PUSH_RETRY_FIRST_DELAY: Duration = Duration::from_secs(5);

/// The longest delay between two retries of one push.
pub const GAME_PUSH_RETRY_MAX_DELAY: Duration = Duration::from_secs(2 * 60);

/// How long the referee keeps its previous HPKE private key after a rotation, to
/// open late registrations (The referee announces its push key).
pub const REFEREE_OLD_KEY_GRACE: Duration = Duration::from_secs(7 * 24 * 60 * 60);

/// The least time between two hello resends to one game group that a
/// registration naming an unknown key id can cause, so a member sending bogus
/// key ids cannot make the referee announce over and over (The referee
/// announces its push key).
pub const REFEREE_HELLO_RESEND_MIN_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// Whether a registration naming an unknown key id may make the referee resend
/// its hello to the group now, given the last such resend `last`.
pub fn hello_resend_due(last: Option<SystemTime>, now: SystemTime) -> bool {
    last.is_none_or(|last| {
        now.duration_since(last)
            .is_ok_and(|since| since >= REFEREE_HELLO_RESEND_MIN_INTERVAL)
    })
}

/// The least age of a game group's referee key before a lost Vyrds device key
/// makes the referee replace it (The referee announces its push key).
pub const REFEREE_FRESH_KEY_MIN_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// Whether a game group gets a fresh referee key because a player's device whose
/// Vyrds key the referee does not hold asked for its view at `asked_at`, under
/// the group's key made at `made_at`. One ask gives at most one fresh key: the
/// next key is made after it.
pub fn fresh_key_due(made_at: SystemTime, asked_at: SystemTime, now: SystemTime) -> bool {
    asked_at >= made_at
        && now
            .duration_since(made_at)
            .is_ok_and(|age| age >= REFEREE_FRESH_KEY_MIN_INTERVAL)
}

/// The wait before each repeat of the referee's hello to a game group in which a
/// member device has not registered (The referee announces its push key). A device
/// added after the referee can get the hello before the settings that name the
/// referee, and drops it; one without a push token never registers, so the
/// repeats end.
pub const REFEREE_HELLO_REPEAT_DELAYS: [Duration; 6] = [
    Duration::from_secs(10),
    Duration::from_secs(60),
    Duration::from_secs(10 * 60),
    Duration::from_secs(60 * 60),
    Duration::from_secs(6 * 60 * 60),
    Duration::from_secs(24 * 60 * 60),
];

/// How long after the last hello the next repeat goes out, once `repeats` went
/// out already; `None` when there are no more.
pub fn hello_repeat_after(repeats: usize) -> Option<Duration> {
    REFEREE_HELLO_REPEAT_DELAYS.get(repeats).copied()
}

/// A user's game push setting (Each user chooses every move or my turn).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum GamePushSetting {
    /// Push when the turn passes to the user and when a game ends.
    #[default]
    MyTurn,
    /// Also push for every other player's move.
    EveryMove,
}

/// What a game push says (The game push payload is sealed per device).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GamePushKind {
    /// The turn passed to the recipient.
    YourTurn,
    /// Another player moved.
    Move,
    /// The game finished.
    GameOver,
}

impl GamePushKind {
    /// Whether a push of this kind is retried on a transient failure (Referee
    /// retries only turn pushes).
    pub fn retried(self) -> bool {
        matches!(self, GamePushKind::YourTurn | GamePushKind::GameOver)
    }

    /// Whether pushes of this kind are coalesced ([`coalesce`]).
    pub fn coalesced(self) -> bool {
        matches!(self, GamePushKind::Move)
    }

    /// The device-side text for a room (iOS extension and Android).
    pub fn text(self, room: &str) -> String {
        match self {
            GamePushKind::YourTurn => format!("Your turn in {room}"),
            GamePushKind::Move => format!("New move in {room}"),
            GamePushKind::GameOver => format!("Game over in {room}"),
        }
    }
}

/// One side of a folded game event: who is on turn and whether it is over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameMoment<U> {
    /// The player on turn, if the game is running.
    pub on_turn: Option<U>,
    /// Whether the fold is finished.
    pub finished: bool,
}

/// One folded game event, as the referee's push policy sees it.
#[derive(Debug, Clone)]
pub struct FoldedEvent<'a, U> {
    /// The game before the event.
    pub before: &'a GameMoment<U>,
    /// The game after the event.
    pub after: &'a GameMoment<U>,
    /// The game's players (spectators are never in it).
    pub players: &'a [U],
    /// The user whose device sent the event.
    pub mover: &'a U,
    /// Whether the event is a move (a `GameMove`), the only event that can make
    /// a `MOVE` push.
    pub is_move: bool,
}

/// game-push: The referee pushes only what each player chose. The players to push
/// for one folded event and what to tell each, in `players` order:
/// - `GameOver` to every player when the event finished the game;
/// - `YourTurn` to the player the turn passed to (on turn after, not before);
/// - `Move` for a move to every other player whose setting is `EveryMove`.
///
/// The mover and muted players get nothing; spectators are not in `players`.
pub fn recipients<U, S, M>(
    event: &FoldedEvent<'_, U>,
    setting: S,
    muted: M,
) -> Vec<(U, GamePushKind)>
where
    U: PartialEq + Clone,
    S: Fn(&U) -> GamePushSetting,
    M: Fn(&U) -> bool,
{
    let FoldedEvent {
        before,
        after,
        players,
        mover,
        is_move,
    } = *event;
    if before.finished {
        return Vec::new();
    }
    let mut out = Vec::new();
    for player in players {
        if player == mover || muted(player) || out.iter().any(|(u, _)| u == player) {
            continue;
        }
        let kind = if after.finished {
            Some(GamePushKind::GameOver)
        } else if after.on_turn.as_ref() == Some(player) && before.on_turn.as_ref() != Some(player)
        {
            Some(GamePushKind::YourTurn)
        } else if is_move && setting(player) == GamePushSetting::EveryMove {
            Some(GamePushKind::Move)
        } else {
            None
        };
        if let Some(kind) = kind {
            out.push((player.clone(), kind));
        }
    }
    out
}

/// When a `MOVE` push may go out ([`coalesce`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Coalesce {
    /// Send it now.
    SendNow,
    /// Hold it (replacing any held one) and send the latest at this time.
    HoldUntil(SystemTime),
}

/// game-push: The referee pushes only what each player chose. At most one `MOVE`
/// push per device per group every [`GAME_MOVE_PUSH_MIN_INTERVAL`]: `last_sent`
/// is when the last one went to that device for that group.
pub fn coalesce(last_sent: Option<SystemTime>, now: SystemTime) -> Coalesce {
    match last_sent {
        Some(at) => {
            let due = at + GAME_MOVE_PUSH_MIN_INTERVAL;
            if now >= due {
                Coalesce::SendNow
            } else {
                Coalesce::HoldUntil(due)
            }
        }
        None => Coalesce::SendNow,
    }
}

/// The delay before retry number `attempt` (1-based) of a turn push, or `None`
/// once the retry would land after [`GAME_PUSH_RETRY_WINDOW`] from `first_try`.
pub fn retry_after(first_try: SystemTime, attempt: u32, now: SystemTime) -> Option<Duration> {
    let shift = attempt.saturating_sub(1).min(16);
    let delay = GAME_PUSH_RETRY_FIRST_DELAY
        .saturating_mul(1u32 << shift)
        .min(GAME_PUSH_RETRY_MAX_DELAY);
    let elapsed = now.duration_since(first_try).unwrap_or_default();
    (elapsed + delay <= GAME_PUSH_RETRY_WINDOW).then_some(delay)
}

/// game-push: Only the referee can read a registration. The HPKE `info` of a
/// registration: [`GAME_PUSH_REG_LABEL`], the group id, the sending user, the
/// sending device and the referee's `key_id`, each preceded by its u32 length so
/// no two splits collide.
pub fn registration_info(group_id: &[u8], user: &str, device_id: &[u8], key_id: &[u8]) -> Vec<u8> {
    framed(&[
        GAME_PUSH_REG_LABEL,
        group_id,
        user.as_bytes(),
        device_id,
        key_id,
    ])
}

/// The AEAD associated data of a sealed game push: [`GAME_PUSH_AEAD_LABEL`] ‖
/// `kid`.
pub fn push_aad(kid: &[u8]) -> Vec<u8> {
    let mut aad = Vec::with_capacity(GAME_PUSH_AEAD_LABEL.len() + kid.len());
    aad.extend_from_slice(GAME_PUSH_AEAD_LABEL);
    aad.extend_from_slice(kid);
    aad
}

/// `body` padded to `size`: a big-endian u16 length, the body, zero fill. `None`
/// when it does not fit.
pub fn pad(body: &[u8], size: usize) -> Option<Vec<u8>> {
    let len = u16::try_from(body.len()).ok()?;
    if body.len() + 2 > size {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(body);
    out.resize(size, 0);
    Some(out)
}

/// The body inside a [`pad`]ded buffer, or `None` when its length is out of range
/// or the fill is not all zero.
pub fn unpad(padded: &[u8]) -> Option<&[u8]> {
    let (head, rest) = padded.split_first_chunk::<2>()?;
    let len = usize::from(u16::from_be_bytes(*head));
    let body = rest.get(..len)?;
    let fill = rest.get(len..)?;
    fill.iter().all(|b| *b == 0).then_some(body)
}

/// `name` cut to at most [`MAX_ROOM_NAME_BYTES`] bytes at a char boundary.
pub fn cut_room_name(name: &str) -> &str {
    if name.len() <= MAX_ROOM_NAME_BYTES {
        return name;
    }
    let mut end = MAX_ROOM_NAME_BYTES;
    while !name.is_char_boundary(end) {
        end -= 1;
    }
    &name[..end]
}

pub(crate) fn framed(fields: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fields.iter().map(|f| f.len() + 4).sum());
    for field in fields {
        out.extend_from_slice(&(field.len() as u32).to_be_bytes());
        out.extend_from_slice(field);
    }
    out
}
