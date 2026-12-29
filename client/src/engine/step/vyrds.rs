//! vyrds-games: the device's pure rules for the seats of a Vyrds game and for
//! its device key (change `vyrds-games`). The seats themselves are folded by
//! `protocol::vyrds_games::Seats`, the rule the referee uses too.

use protocol::vyrds_games::{SeatPhase, Seats};

/// vyrds-games: Only Vyrds players are offered and invited. Whether a device
/// answers a Vyrds game with one `GameResign`: its user has Vyrds off, is an
/// invitee who has not answered, and no resign of theirs is already sending.
pub fn declines<U: Clone + PartialEq>(
    plays_vyrds: bool,
    own: &U,
    seats: &Seats<U>,
    resign_sending: bool,
) -> bool {
    !plays_vyrds && !resign_sending && seats.can_join(own)
}

/// Whether `own` takes part in a Vyrds game that is waiting or being played:
/// the starter or a joined invitee while seats fill, a player once active.
pub fn takes_part<U: Clone + PartialEq>(own: &U, seats: &Seats<U>) -> bool {
    match seats.phase() {
        SeatPhase::Waiting => seats.joined().contains(own),
        SeatPhase::Active => seats.is_player(own),
        SeatPhase::Cancelled => false,
    }
}

/// vyrds-games: A device announces its Vyrds key. Whether the key is due in a
/// game group: the group's referee has announced its key (`referee_key_id`),
/// and the device has not posted this key since it was last added or since
/// the referee's key last changed. Before the referee's hello nothing is due:
/// the referee cannot read what was sent before it joined.
pub fn key_post_due(
    posted: Option<(&[u8], &[u8])>,
    current: &[u8],
    referee_key_id: Option<&[u8]>,
) -> bool {
    referee_key_id.is_some_and(|key_id| posted != Some((current, key_id)))
}

/// vyrds-games: The referee is the judge of a Vyrds game. Whether a
/// `VyrdsFromReferee` is believed: it arrived in a game group and its MLS
/// sender is the user the group names as referee.
pub fn answer_believed(in_game_group: bool, referee: Option<&str>, sender: &str) -> bool {
    in_game_group && referee.is_some_and(|referee| !referee.is_empty() && referee == sender)
}

/// What a device keeps of the referee's newest answer about one game. The
/// views, the ruleset and the refusal are `vyrds.v1` bytes.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Table {
    /// The number of accepted moves.
    pub move_number: u32,
    /// The table with no rack; empty until the referee sent one.
    pub public_view: Vec<u8>,
    /// This device's own view, with its rack; empty when it never got one.
    pub own_view: Vec<u8>,
    /// The number of accepted moves `own_view` shows.
    pub own_move_number: u32,
    /// The game's ruleset; empty until the referee sent it.
    pub ruleset: Vec<u8>,
    /// The refusal of this device's last move; empty when there is none.
    pub refusal: Vec<u8>,
    /// The device was out of the game group since the last answer: the game may
    /// have gone on without it.
    pub behind: bool,
}

impl std::fmt::Debug for Table {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Table")
            .field("move_number", &self.move_number)
            .field("public_view_bytes", &self.public_view.len())
            .field("own_view_bytes", &self.own_view.len())
            .field("own_move_number", &self.own_move_number)
            .field("refused", &!self.refusal.is_empty())
            .field("behind", &self.behind)
            .finish_non_exhaustive()
    }
}

impl Table {
    /// Whether the device holds its own view of the game as it stands.
    pub fn own_is_current(&self) -> bool {
        !self.own_view.is_empty() && self.own_move_number == self.move_number
    }

    /// self-rejoin: A device returns without help. Whether the referee has to
    /// be asked what happened while this device was out of the game group. The
    /// last view of a game that has ended stays right.
    pub fn is_outdated(&self) -> bool {
        self.behind && !crate::vyrds::view::has_ended(self.newest_view())
    }

    /// The newest view the device holds: its own when that is current,
    /// otherwise the table with no rack.
    pub fn newest_view(&self) -> &[u8] {
        if self.own_is_current() {
            &self.own_view
        } else {
            &self.public_view
        }
    }

    /// Keeps the ruleset an answer carried for everyone, when it carried one.
    pub fn take_public_ruleset(&mut self, ruleset: &[u8]) {
        if !ruleset.is_empty() {
            self.ruleset = ruleset.to_vec();
        }
    }
}

/// vyrds-games: A late device gets its view by asking. Whether the device of
/// a user who plays Vyrds and holds no seat in an active game asks for the
/// table: it holds no table or no ruleset of the game, and no sync request of
/// it is waiting.
pub fn watcher_sync_due(plays: bool, table_and_ruleset_held: bool, sync_waiting: bool) -> bool {
    plays && !table_and_ruleset_held && !sync_waiting
}

/// vyrds-games: A late device gets its view by asking. Whether an answer
/// settles the sync requests of a device whose user holds no seat: such a
/// device is answered with the table and no part, so the table is its answer.
pub fn watcher_sync_answered(seated: bool, public_view_present: bool) -> bool {
    !seated && public_view_present
}

/// vyrds-games: Turning Vyrds off resigns unfinished games. Whether a game is
/// unfinished for `own`: they take part in it, and it has not ended.
pub fn unfinished<U: Clone + PartialEq>(own: &U, seats: &Seats<U>, ended: bool) -> bool {
    takes_part(own, seats) && !(seats.phase() == SeatPhase::Active && ended)
}

/// The part of an answer this device opened.
#[derive(Clone, Copy)]
pub struct OwnPart<'a> {
    /// The seat's view, or empty.
    pub view: &'a [u8],
    /// The refusal, or empty.
    pub refusal: &'a [u8],
    /// The ruleset, or empty.
    pub ruleset: &'a [u8],
}

/// vyrds-games: The referee is the judge of a Vyrds game. What a device keeps
/// after an answer that says the game has `move_number` accepted moves:
/// `None` when the answer is older than what it holds. A newer answer replaces
/// the public view it carries and drops the kept refusal; the own part, when
/// there is one, replaces the own view, the ruleset and the refusal it
/// carries. An own view the answer does not replace stays, marked by its older
/// move number.
pub fn merge_answer(
    stored: Option<&Table>,
    move_number: u32,
    public_view: &[u8],
    own: Option<OwnPart<'_>>,
) -> Option<Table> {
    if stored.is_some_and(|table| table.move_number > move_number) {
        return None;
    }
    let advanced = stored.is_none_or(|table| move_number > table.move_number);
    let mut table = stored.cloned().unwrap_or_default();
    table.move_number = move_number;
    table.behind = false;
    if !public_view.is_empty() {
        table.public_view = public_view.to_vec();
    }
    if advanced {
        table.refusal.clear();
    }
    if let Some(own) = own {
        if !own.view.is_empty() {
            table.own_view = own.view.to_vec();
            table.own_move_number = move_number;
        }
        if !own.ruleset.is_empty() {
            table.ruleset = own.ruleset.to_vec();
        }
        if !own.refusal.is_empty() {
            table.refusal = own.refusal.to_vec();
        }
    }
    Some(table)
}

/// What [`sync_due`] reads about one Vyrds game on this device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncFacts {
    /// The user has Vyrds on.
    pub plays: bool,
    /// The game is active and the user holds a seat.
    pub seated: bool,
    /// The device holds its own view of the game as it stands.
    pub own_current: bool,
    /// A sync request of this device is unanswered.
    pub sync_waiting: bool,
    /// The device has just posted its key in the game group.
    pub key_posted_now: bool,
    /// The referee has answered about this game at least once.
    pub referee_answered: bool,
}

/// vyrds-games: A late device gets its view by asking. Whether the device
/// sends a sync request: its user plays the game, it holds no current view of
/// its own, no sync request of it is waiting, and either it has just posted
/// its key (a new device, a new key, a referee that came back with a new key)
/// or the referee has answered without a part for it.
pub fn sync_due(facts: SyncFacts) -> bool {
    facts.plays
        && facts.seated
        && !facts.own_current
        && !facts.sync_waiting
        && (facts.key_posted_now || facts.referee_answered)
}

/// Why a move is not sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveRefusal {
    /// The game is not active, or the user holds no seat in it.
    NotSeated,
    /// The device holds no current view of its own to move from.
    NoView,
    /// A move of this device waits for the referee.
    MoveWaiting,
}

/// vyrds-games: The game waits for the referee. Whether a device sends a move:
/// its user holds a seat in the active game, it holds its own current view,
/// and no move of it is waiting.
pub fn may_send_move(
    seated: bool,
    own_current: bool,
    move_waiting: bool,
) -> Result<(), MoveRefusal> {
    if !seated {
        Err(MoveRefusal::NotSeated)
    } else if move_waiting {
        Err(MoveRefusal::MoveWaiting)
    } else if !own_current {
        Err(MoveRefusal::NoView)
    } else {
        Ok(())
    }
}
