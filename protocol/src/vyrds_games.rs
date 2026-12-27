//! vyrds-games: what the device core, the chat server and the referee share for
//! Vyrds, a chat-carried game (change `vyrds-games`): the game kinds a server
//! offers, the sizes, labels and padding of the sealed bodies, the two HPKE
//! `info` builders and the seat rule. No rule of play lives here: the referee
//! judges a Vyrds game with the Vyrds crates.

use crate::game_push::{framed, pad, unpad};
use crate::wire_transport::MAX_APPLICATION_CIPHERTEXT_BYTES;

/// `GameKind.GAME_KIND_DOTS_AND_BOXES` as a number: Pipopipette.
pub const GAME_KIND_PIPOPIPETTE: u32 = 1;

/// `GameKind.GAME_KIND_VYRDS` as a number.
pub const GAME_KIND_VYRDS: u32 = 2;

/// The domain-separation label in the HPKE `info` of a `VyrdsToReferee`
/// (vyrds-games: Moves go sealed to the referee).
pub const VYRDS_TO_REFEREE_LABEL: &[u8] = b"vyajena.v1 vyrds-to-referee";

/// The domain-separation label in the HPKE `info` of a `VyrdsSealedPart`
/// (vyrds-games: A rack reaches only its player's devices).
pub const VYRDS_FROM_REFEREE_LABEL: &[u8] = b"vyajena.v1 vyrds-from-referee";

/// The fixed plaintext size of a padded `VyrdsRequest`: every move and every
/// sync request seals to the same number of bytes.
pub const VYRDS_REQUEST_PADDED_BYTES: usize = 512;

/// A padded `VyrdsReply` is a whole number of buckets of this size.
pub const VYRDS_VIEW_BUCKET_BYTES: usize = 1024;

/// The largest padded `VyrdsReply`: half of an application message, so one
/// part always fits beside the public view.
pub const VYRDS_VIEW_MAX_PADDED_BYTES: usize = MAX_APPLICATION_CIPHERTEXT_BYTES / 2;

/// The most bytes one `VyrdsFromReferee` holds in its public view, its ruleset
/// and its sealed parts together. An answer with more is sent as several
/// bodies, so that each stays under the size of an application message with
/// room for its envelope.
pub const VYRDS_ANSWER_MAX_BYTES: usize = MAX_APPLICATION_CIPHERTEXT_BYTES * 3 / 4;

/// The length of a `VyrdsRequest.request_id`: 16 random bytes.
pub const VYRDS_REQUEST_ID_BYTES: usize = 16;

/// The length of a `VyrdsDeviceKey.hpke_public_key`: an X25519 public key.
pub const VYRDS_DEVICE_KEY_BYTES: usize = 32;

/// The fewest players of a Vyrds game: the starter and one invitee.
pub const VYRDS_MIN_PLAYERS: usize = 2;

/// The most players of a Vyrds game: the starter and three invitees.
pub const VYRDS_MAX_PLAYERS: usize = 4;

const VIEW_LENGTH_BYTES: usize = 4;

/// Why a `[game] kinds` setting is refused (vyrds-games: Vyrds is offered only
/// when the referee plays it).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GameKindsError {
    /// A name that is no game this server knows.
    #[error("unknown game kind {0:?}; known kinds are \"pipopipette\" and \"vyrds\"")]
    Unknown(String),
    /// `kinds` is set and the server offers no referee.
    #[error("kinds needs a referee: set [game] referee")]
    NoReferee,
}

/// The `GameKind` number of a `[game] kinds` name.
pub fn game_kind_from_name(name: &str) -> Option<u32> {
    match name {
        "pipopipette" => Some(GAME_KIND_PIPOPIPETTE),
        "vyrds" => Some(GAME_KIND_VYRDS),
        _ => None,
    }
}

/// vyrds-games: Vyrds is offered only when the referee plays it. The `GameKind`
/// numbers a chat server lists for its `[game] kinds` names, in the order given
/// and without repeats. `names` is `None` when the setting is absent.
pub fn configured_game_kinds<S: AsRef<str>>(
    has_referee: bool,
    names: Option<&[S]>,
) -> Result<Vec<u32>, GameKindsError> {
    let Some(names) = names else {
        return Ok(Vec::new());
    };
    let mut kinds = Vec::with_capacity(names.len());
    for name in names {
        let name = name.as_ref();
        let kind =
            game_kind_from_name(name).ok_or_else(|| GameKindsError::Unknown(name.to_owned()))?;
        if !kinds.contains(&kind) {
            kinds.push(kind);
        }
    }
    if !has_referee {
        return Err(GameKindsError::NoReferee);
    }
    Ok(kinds)
}

/// vyrds-games: Vyrds is offered only when the referee plays it. The games a
/// device offers from a `GetSelfResponse`: none without a referee, Pipopipette
/// alone when a server that names a referee lists nothing, else the listed
/// kinds this device knows.
pub fn offered_game_kinds(has_referee: bool, listed: &[u32]) -> Vec<u32> {
    if !has_referee {
        return Vec::new();
    }
    if listed.is_empty() {
        return vec![GAME_KIND_PIPOPIPETTE];
    }
    let mut kinds = Vec::with_capacity(listed.len());
    for kind in listed {
        if matches!(*kind, GAME_KIND_PIPOPIPETTE | GAME_KIND_VYRDS) && !kinds.contains(kind) {
            kinds.push(*kind);
        }
    }
    kinds
}

/// vyrds-games: Moves go sealed to the referee. The HPKE `info` of a
/// `VyrdsToReferee`: [`VYRDS_TO_REFEREE_LABEL`], the group id, the game id, the
/// sending user, the sending device and the referee's `key_id`, each preceded
/// by its u32 length so no two splits collide.
pub fn to_referee_info(
    group_id: &[u8],
    game_id: &[u8],
    user: &str,
    device_id: &[u8],
    key_id: &[u8],
) -> Vec<u8> {
    framed(&[
        VYRDS_TO_REFEREE_LABEL,
        group_id,
        game_id,
        user.as_bytes(),
        device_id,
        key_id,
    ])
}

/// vyrds-games: A rack reaches only its player's devices. The HPKE `info` of a
/// `VyrdsSealedPart`: [`VYRDS_FROM_REFEREE_LABEL`], the group id, the game id
/// and the user and device the part is for, each preceded by its u32 length.
pub fn from_referee_info(group_id: &[u8], game_id: &[u8], user: &str, device_id: &[u8]) -> Vec<u8> {
    framed(&[
        VYRDS_FROM_REFEREE_LABEL,
        group_id,
        game_id,
        user.as_bytes(),
        device_id,
    ])
}

/// An encoded `VyrdsRequest` padded to [`VYRDS_REQUEST_PADDED_BYTES`]. `None`
/// when it does not fit.
pub fn pad_request(body: &[u8]) -> Option<Vec<u8>> {
    pad(body, VYRDS_REQUEST_PADDED_BYTES)
}

/// The encoded `VyrdsRequest` inside a [`pad_request`] buffer. `None` when the
/// buffer has another size, its length is out of range or its fill is not zero.
pub fn unpad_request(padded: &[u8]) -> Option<&[u8]> {
    if padded.len() != VYRDS_REQUEST_PADDED_BYTES {
        return None;
    }
    unpad(padded)
}

/// An encoded `VyrdsReply` padded to the next multiple of
/// [`VYRDS_VIEW_BUCKET_BYTES`]: a big-endian u32 length, the body, zero fill.
/// `None` when the result would pass [`VYRDS_VIEW_MAX_PADDED_BYTES`].
pub fn pad_view(body: &[u8]) -> Option<Vec<u8>> {
    let len = u32::try_from(body.len()).ok()?;
    let size = body
        .len()
        .checked_add(VIEW_LENGTH_BYTES)?
        .div_ceil(VYRDS_VIEW_BUCKET_BYTES)
        .checked_mul(VYRDS_VIEW_BUCKET_BYTES)?;
    if size > VYRDS_VIEW_MAX_PADDED_BYTES {
        return None;
    }
    let mut out = Vec::with_capacity(size);
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(body);
    out.resize(size, 0);
    Some(out)
}

/// The encoded `VyrdsReply` inside a [`pad_view`] buffer. `None` when the
/// buffer is empty, too large or not a whole number of buckets, when its
/// length is out of range, when a smaller buffer would have held the body, or
/// when its fill is not zero.
pub fn unpad_view(padded: &[u8]) -> Option<&[u8]> {
    if padded.is_empty()
        || padded.len() > VYRDS_VIEW_MAX_PADDED_BYTES
        || !padded.len().is_multiple_of(VYRDS_VIEW_BUCKET_BYTES)
    {
        return None;
    }
    let (head, rest) = padded.split_first_chunk::<VIEW_LENGTH_BYTES>()?;
    let len = usize::try_from(u32::from_be_bytes(*head)).ok()?;
    let body = rest.get(..len)?;
    let fill = rest.get(len..)?;
    if fill.len() >= VYRDS_VIEW_BUCKET_BYTES || !fill.iter().all(|b| *b == 0) {
        return None;
    }
    Some(body)
}

/// What a `GameStart` of kind Vyrds carries, as plain values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VyrdsStart<'a, U> {
    /// The named players in turn order, the starter first.
    pub players: &'a [U],
    /// `GameStart.open_seats`.
    pub open_seats: u32,
    /// `GameStart.box_rows`.
    pub box_rows: u32,
    /// `GameStart.box_cols`.
    pub box_cols: u32,
    /// `GameStart.move_timeout_ms`.
    pub move_timeout_ms: u32,
}

/// vyrds-games: Seats are filled with the game events. Whether `start`, sent by
/// `sender`, starts a Vyrds game: the starter first, then one to three distinct
/// invitees, with no open seat, no board size and no move clock.
pub fn start_is_valid<U: PartialEq>(sender: &U, start: &VyrdsStart<'_, U>) -> bool {
    if start.open_seats != 0
        || start.box_rows != 0
        || start.box_cols != 0
        || start.move_timeout_ms != 0
    {
        return false;
    }
    if !(VYRDS_MIN_PLAYERS..=VYRDS_MAX_PLAYERS).contains(&start.players.len()) {
        return false;
    }
    if start.players.first() != Some(sender) {
        return false;
    }
    start.players.iter().enumerate().all(|(i, player)| {
        !start
            .players
            .iter()
            .skip(i + 1)
            .any(|other| other == player)
    })
}

/// One `GameEvent` of kind Vyrds, as the seat rule sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatEvent<'a, U> {
    /// `GameStart`.
    Start(VyrdsStart<'a, U>),
    /// `GameJoin`.
    Join,
    /// `GameBegin`.
    Begin,
    /// `GameResign`.
    Resign,
    /// `GameMove`: never used for Vyrds.
    Move,
    /// `GameTimeout`: never used for Vyrds.
    Timeout,
}

/// Where the seats of a Vyrds game stand.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatPhase {
    /// Started; invitees are still answering.
    Waiting,
    /// Every seat is settled: the referee opens the game and play goes through
    /// the sealed bodies.
    Active,
    /// Ended before it became active: the starter cancelled, or too few
    /// invitees were left.
    Cancelled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Seat<U> {
    user: U,
    joined: bool,
}

/// vyrds-games: Seats are filled with the game events. The seats of one Vyrds
/// game: the fold of its `GameEvent`s in `server_seq` order. The device core and
/// the referee use this one rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Seats<U> {
    seats: Vec<Seat<U>>,
    declined: Vec<U>,
    phase: SeatPhase,
    called_off: bool,
}

impl<U: Clone + PartialEq> Seats<U> {
    /// The seats a valid start by `sender` defines, or `None` for a start that
    /// breaks the limits ([`start_is_valid`]). The starter is joined by starting.
    pub fn open(sender: &U, start: &VyrdsStart<'_, U>) -> Option<Self> {
        if !start_is_valid(sender, start) {
            return None;
        }
        let seats = start
            .players
            .iter()
            .enumerate()
            .map(|(i, user)| Seat {
                user: user.clone(),
                joined: i == 0,
            })
            .collect();
        Some(Self {
            seats,
            declined: Vec::new(),
            phase: SeatPhase::Waiting,
            called_off: false,
        })
    }

    /// The seats after every event of a game's log, each with its sender: the
    /// first valid start opens the game and the rest are applied in order.
    /// `None` when the log holds no valid start.
    pub fn fold<'a, I>(events: I) -> Option<Self>
    where
        U: 'a,
        I: IntoIterator<Item = (&'a U, SeatEvent<'a, U>)>,
    {
        let mut seats: Option<Self> = None;
        for (sender, event) in events {
            match seats.as_mut() {
                Some(seats) => {
                    seats.apply(sender, &event);
                }
                None => {
                    if let SeatEvent::Start(start) = &event {
                        seats = Self::open(sender, start);
                    }
                }
            }
        }
        seats
    }

    /// Applies one later event from `sender`. Returns whether it changed the
    /// seats; an event the rule ignores changes nothing. After activation only a
    /// player's `GameResign` counts, and it calls the game off ([`Self::called_off`]).
    pub fn apply(&mut self, sender: &U, event: &SeatEvent<'_, U>) -> bool {
        if matches!(event, SeatEvent::Resign) && !self.called_off && self.is_player(sender) {
            self.called_off = true;
            return true;
        }
        if self.phase != SeatPhase::Waiting {
            return false;
        }
        match event {
            SeatEvent::Start(_) | SeatEvent::Move | SeatEvent::Timeout => false,
            SeatEvent::Join => self.join(sender),
            SeatEvent::Begin => self.begin(sender),
            SeatEvent::Resign => self.resign(sender),
        }
    }

    fn join(&mut self, sender: &U) -> bool {
        let Some(seat) = self
            .seats
            .iter_mut()
            .find(|seat| seat.user == *sender && !seat.joined)
        else {
            return false;
        };
        seat.joined = true;
        self.settle();
        true
    }

    fn begin(&mut self, sender: &U) -> bool {
        if !self.is_starter(sender) || self.joined_count() < VYRDS_MIN_PLAYERS {
            return false;
        }
        self.seats.retain(|seat| seat.joined);
        self.phase = SeatPhase::Active;
        true
    }

    fn resign(&mut self, sender: &U) -> bool {
        if self.is_starter(sender) {
            self.phase = SeatPhase::Cancelled;
            return true;
        }
        let Some(index) = self.seats.iter().position(|seat| seat.user == *sender) else {
            return false;
        };
        let seat = self.seats.remove(index);
        self.declined.push(seat.user);
        if self.seats.len() < VYRDS_MIN_PLAYERS {
            self.phase = SeatPhase::Cancelled;
        } else {
            self.settle();
        }
        true
    }

    fn settle(&mut self) {
        if self.seats.len() >= VYRDS_MIN_PLAYERS && self.seats.iter().all(|seat| seat.joined) {
            self.phase = SeatPhase::Active;
        }
    }

    fn is_starter(&self, user: &U) -> bool {
        self.seats.first().is_some_and(|seat| seat.user == *user)
    }

    fn joined_count(&self) -> usize {
        self.seats.iter().filter(|seat| seat.joined).count()
    }

    /// Where the seats stand.
    pub fn phase(&self) -> SeatPhase {
        self.phase
    }

    /// The user who started the game.
    pub fn starter(&self) -> Option<&U> {
        self.seats.first().map(|seat| &seat.user)
    }

    /// The order of play once the game is active: the starter, then the joined
    /// invitees in start order. Empty until then.
    pub fn order(&self) -> Vec<U> {
        if self.phase != SeatPhase::Active {
            return Vec::new();
        }
        self.seats.iter().map(|seat| seat.user.clone()).collect()
    }

    /// The players who have joined so far, in start order.
    pub fn joined(&self) -> Vec<U> {
        self.seats
            .iter()
            .filter(|seat| seat.joined)
            .map(|seat| seat.user.clone())
            .collect()
    }

    /// The invitees who have not answered yet, in start order.
    pub fn waiting_for(&self) -> Vec<U> {
        if self.phase != SeatPhase::Waiting {
            return Vec::new();
        }
        self.seats
            .iter()
            .filter(|seat| !seat.joined)
            .map(|seat| seat.user.clone())
            .collect()
    }

    /// game-exit: A game the referee never opened can be cancelled. Whether a
    /// player sent a `GameResign` after activation. It ends the game only for
    /// whoever holds no answer of the referee: a game the referee opened is
    /// played on by its answers alone.
    pub fn called_off(&self) -> bool {
        self.called_off
    }

    /// The invitees who declined, in the order they did.
    pub fn declined(&self) -> &[U] {
        &self.declined
    }

    /// Whether `user` holds a seat of the active game.
    pub fn is_player(&self, user: &U) -> bool {
        self.phase == SeatPhase::Active && self.seats.iter().any(|seat| seat.user == *user)
    }

    /// Whether a `GameJoin` from `user` would take a seat now.
    pub fn can_join(&self, user: &U) -> bool {
        self.phase == SeatPhase::Waiting
            && self
                .seats
                .iter()
                .any(|seat| seat.user == *user && !seat.joined)
    }

    /// Whether a `GameBegin` from `user` would start play now.
    pub fn can_begin(&self, user: &U) -> bool {
        self.phase == SeatPhase::Waiting
            && self.is_starter(user)
            && self.joined_count() >= VYRDS_MIN_PLAYERS
    }
}
