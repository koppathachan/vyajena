//! la-pipopipette: the pure Dots and Boxes engine (change `la-pipopipette`).
//!
//! A game is the fold of its ordered events (la-pipopipette: A game is its
//! encrypted event log). This crate is that fold: a pure function from an
//! ordered list of resolved events to a board state, with **no I/O, no clock and
//! no randomness** (la-pipopipette: Game engine is pure and deterministic). Every
//! device that holds the same events computes the identical board, turn and
//! result.
//!
//! The engine is generic over the player-id type `P` (`Clone + Ord`), so the
//! crate depends on nothing from the device core; the core instantiates it with
//! its own `UserId` and the referee with the same. The engine works on resolved
//! events: the caller (the core store) turns each inbound `GameEvent` into an
//! [`Event`] whose `actor` is the sending device's user (la-pipopipette: Illegal
//! and duplicate events are ignored — the player is the sender), orders them by
//! `server_seq`, and folds them here. Membership drop-out (a removed member, a
//! closed DM) is supplied as a [`EventKind::Resign`] for that user, synthesized by
//! the store with no message sent.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};

/// An edge's orientation on the dots grid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Orientation {
    /// Between a dot and the dot to its right.
    Horizontal,
    /// Between a dot and the dot below it.
    Vertical,
}

/// One edge of the dots grid: an orientation and the (row, col) of its top/left
/// endpoint dot. A horizontal edge at `(r, c)` joins dots `(r, c)`–`(r, c+1)` and
/// is valid for `r in 0..=box_rows`, `c in 0..box_cols`; a vertical edge joins
/// `(r, c)`–`(r+1, c)` and is valid for `r in 0..box_rows`, `c in 0..=box_cols`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Edge {
    /// Horizontal or vertical.
    pub orientation: Orientation,
    /// The dot row of the top/left endpoint.
    pub row: u32,
    /// The dot column of the top/left endpoint.
    pub col: u32,
}

impl Edge {
    /// A horizontal edge at `(row, col)`.
    pub fn horizontal(row: u32, col: u32) -> Self {
        Self {
            orientation: Orientation::Horizontal,
            row,
            col,
        }
    }

    /// A vertical edge at `(row, col)`.
    pub fn vertical(row: u32, col: u32) -> Self {
        Self {
            orientation: Orientation::Vertical,
            row,
            col,
        }
    }
}

/// What one game event does, with its actor already resolved to a player.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind<P> {
    /// Define the board and the named roster. Only the first valid Start for a
    /// game takes effect (la-pipopipette: Starting a game).
    Start {
        /// Boxes vertically.
        box_rows: u32,
        /// Boxes horizontally.
        box_cols: u32,
        /// Named invitees in turn order, the starter first (may be empty).
        players: Vec<P>,
        /// Open seats any conversation member may claim.
        open_seats: u32,
        /// Optional per-move clock in milliseconds (0 = no timeout).
        move_timeout_ms: u32,
    },
    /// The actor confirms participation: a named invitee accepting, or any member
    /// claiming an open seat first-come (la-pipopipette: Joining and activation).
    Join,
    /// The starter begins the game early, closing the remaining seats
    /// (la-pipopipette: Joining and activation).
    Begin,
    /// The actor, who must be the player on turn, draws one edge
    /// (la-pipopipette: Making a move and capturing boxes).
    Move {
        /// The game's next expected move number (monotonic from 0).
        move_number: u32,
        /// The single edge claimed.
        edge: Edge,
    },
    /// The actor forfeits; its turns are skipped (la-pipopipette: Resigning). The
    /// store also synthesizes this for a member removed from the group or a closed
    /// DM, with no message sent.
    Resign,
    /// Any player reports that the on-turn player's move clock expired; the
    /// on-turn player is then treated as resigned (la-pipopipette: Optional
    /// per-move clock). Validated against the event's server-accept time.
    Timeout,
    /// The actor's user was removed from the game's hidden game group at this
    /// point of the log (hidden-game-groups: Removal from a game group never
    /// decides a game). A game the actor still takes part in ends void: no
    /// winner, no loser, nobody resigned. Synthesized by the store from the
    /// removal commit's `server_seq`; never sent.
    Removed,
}

/// One resolved game event: who did it, what, and when the server accepted it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event<P> {
    /// The sending device's player.
    pub actor: P,
    /// The action.
    pub kind: EventKind<P>,
    /// The server-assigned accept time in Unix milliseconds. Drives the optional
    /// per-move clock only (la-pipopipette: Optional per-move clock); the rest of
    /// the fold ignores it, so the engine stays wall-clock-free. Synthetic events
    /// (membership drop-out) pass 0.
    pub accepted_at_ms: i64,
}

/// The outcome of a finished game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameResult<P> {
    /// One player had the most boxes.
    Winner(P),
    /// Two or more players shared the top box count.
    Tie(Vec<P>),
    /// The game ended with no moves played (cancelled before activation).
    NoContest,
    /// A player's removal from the hidden game group ended it (hidden-game-groups:
    /// Removal from a game group never decides a game): no winner and no loser,
    /// shown as "Cancelled", and the referee records nothing.
    Void,
}

/// A self-contained board snapshot, the engine's view of `vyajena.v1.GameState`
/// (la-pipopipette: Late and re-added devices reconstruct from a snapshot). The
/// store maps it to and from the proto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardView<P> {
    /// Boxes vertically.
    pub box_rows: u32,
    /// Boxes horizontally.
    pub box_cols: u32,
    /// The resolved turn order.
    pub players: Vec<P>,
    /// Every claimed edge.
    pub drawn: Vec<Edge>,
    /// Every claimed box: `(row, col, owner)`.
    pub boxes: Vec<(u32, u32, P)>,
    /// Players who have resigned or dropped out.
    pub resigned: Vec<P>,
    /// Whose turn it is; `None` when the game is finished.
    pub player_on_turn: Option<P>,
    /// Whether the game is over.
    pub finished: bool,
}

/// The compact wire form of a [`BoardView`] (la-pipopipette: compact snapshot).
/// Mirrors `vyajena.v1.GameState` field for field; the store maps it to and from
/// the proto. Drawn edges are a canonical LSB-first bitmap and each box owner a
/// one-byte player index (plus one), so even a 25×25 board stays far under the
/// content size cap. A malformed or wrong-length snapshot decodes to `None` and
/// is treated as illegal (la-pipopipette: Illegal and duplicate events are
/// ignored).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot<P> {
    /// Boxes vertically.
    pub box_rows: u32,
    /// Boxes horizontally.
    pub box_cols: u32,
    /// The resolved turn order; every index below points into this.
    pub players: Vec<P>,
    /// Drawn edges as a bitmap in canonical order, LSB-first within each byte:
    /// the `(box_rows + 1) * box_cols` horizontal edges row-major first, then the
    /// `box_rows * (box_cols + 1)` vertical edges row-major.
    pub drawn_edges: Vec<u8>,
    /// One byte per box, row-major: 0 = unclaimed, else the owner's `players`
    /// index plus one.
    pub box_owners: Vec<u8>,
    /// Bit `i` set = `players[i]` has resigned or dropped out.
    pub resigned_mask: u32,
    /// The `players` index of whose turn it is; ignored when `finished`.
    pub player_on_turn: u32,
    /// Whether the game is over.
    pub finished: bool,
}

/// The number of horizontal edges on a `box_rows`×`box_cols` board.
fn horizontal_edge_count(box_rows: u32, box_cols: u32) -> usize {
    (box_rows as usize + 1) * box_cols as usize
}

/// The total number of edges on a `box_rows`×`box_cols` board.
fn total_edge_count(box_rows: u32, box_cols: u32) -> usize {
    horizontal_edge_count(box_rows, box_cols) + box_rows as usize * (box_cols as usize + 1)
}

/// The canonical bitmap index of an edge, or `None` if it is out of range for the
/// board.
fn edge_index(box_rows: u32, box_cols: u32, edge: &Edge) -> Option<usize> {
    match edge.orientation {
        Orientation::Horizontal => {
            if edge.row > box_rows || edge.col >= box_cols {
                return None;
            }
            Some(edge.row as usize * box_cols as usize + edge.col as usize)
        }
        Orientation::Vertical => {
            if edge.row >= box_rows || edge.col > box_cols {
                return None;
            }
            let base = horizontal_edge_count(box_rows, box_cols);
            Some(base + edge.row as usize * (box_cols as usize + 1) + edge.col as usize)
        }
    }
}

/// The edge at a canonical bitmap index, which must be `< total_edge_count`.
fn edge_at(box_rows: u32, box_cols: u32, index: usize) -> Edge {
    let base = horizontal_edge_count(box_rows, box_cols);
    if index < base {
        let cols = box_cols as usize;
        Edge::horizontal((index / cols) as u32, (index % cols) as u32)
    } else {
        let cols = box_cols as usize + 1;
        let offset = index - base;
        Edge::vertical((offset / cols) as u32, (offset % cols) as u32)
    }
}

impl<P: Clone + Ord> BoardView<P> {
    /// Encodes this board into its compact [`Snapshot`] form (la-pipopipette:
    /// compact snapshot). The drawn edges and box owners come out in canonical
    /// order; `view()` already yields them canonically, so a round-trip is exact.
    pub fn to_snapshot(&self) -> Snapshot<P> {
        let total = total_edge_count(self.box_rows, self.box_cols);
        let mut drawn_edges = vec![0u8; total.div_ceil(8)];
        for edge in &self.drawn {
            if let Some(i) = edge_index(self.box_rows, self.box_cols, edge)
                && let Some(byte) = drawn_edges.get_mut(i / 8)
            {
                *byte |= 1u8 << (i % 8);
            }
        }
        let mut box_owners = vec![0u8; self.box_rows as usize * self.box_cols as usize];
        for (row, col, owner) in &self.boxes {
            if let Some(pos) = self.players.iter().position(|p| p == owner) {
                let idx = *row as usize * self.box_cols as usize + *col as usize;
                if let Some(byte) = box_owners.get_mut(idx) {
                    *byte = (pos + 1) as u8;
                }
            }
        }
        let mut resigned_mask = 0u32;
        for user in &self.resigned {
            if let Some(pos) = self.players.iter().position(|p| p == user)
                && pos < 32
            {
                resigned_mask |= 1u32 << pos;
            }
        }
        let player_on_turn = match &self.player_on_turn {
            Some(player) => self.players.iter().position(|p| p == player).unwrap_or(0) as u32,
            None => 0,
        };
        Snapshot {
            box_rows: self.box_rows,
            box_cols: self.box_cols,
            players: self.players.clone(),
            drawn_edges,
            box_owners,
            resigned_mask,
            player_on_turn,
            finished: self.finished,
        }
    }
}

impl<P: Clone + Ord> Snapshot<P> {
    /// Decodes this compact snapshot into a [`BoardView`], or `None` if it is
    /// malformed: out-of-bounds board, a bad player count, a bitmap or owner array
    /// of the wrong length, a set bit beyond the canonical edge range, an owner
    /// byte or turn index past the player list, or a resigned bit for a
    /// non-existent player (la-pipopipette: a malformed snapshot is illegal).
    pub fn to_board(&self) -> Option<BoardView<P>> {
        if !protocol::games::box_grid_in_bounds(self.box_rows, self.box_cols) {
            return None;
        }
        let player_count = u32::try_from(self.players.len()).ok()?;
        if !protocol::games::player_count_in_bounds(player_count) {
            return None;
        }
        let total = total_edge_count(self.box_rows, self.box_cols);
        if self.drawn_edges.len() != total.div_ceil(8) {
            return None;
        }
        if self.box_owners.len() != self.box_rows as usize * self.box_cols as usize {
            return None;
        }
        // Resigned bits and the turn index must name real players.
        if self.players.len() < 32 && (self.resigned_mask >> self.players.len()) != 0 {
            return None;
        }
        if !self.finished && self.player_on_turn as usize >= self.players.len() {
            return None;
        }
        // Drawn edges in canonical order; a set bit past the edge range is not
        // canonical and rejects the snapshot.
        let mut drawn = Vec::new();
        for (byte_idx, byte) in self.drawn_edges.iter().enumerate() {
            for bit in 0..8usize {
                if byte & (1u8 << bit) == 0 {
                    continue;
                }
                let i = byte_idx * 8 + bit;
                if i >= total {
                    return None;
                }
                drawn.push(edge_at(self.box_rows, self.box_cols, i));
            }
        }
        // Box owners in row-major order; an owner byte past the player list rejects.
        let mut boxes = Vec::new();
        for (idx, byte) in self.box_owners.iter().enumerate() {
            if *byte == 0 {
                continue;
            }
            let owner = self.players.get((*byte - 1) as usize)?;
            let row = (idx / self.box_cols as usize) as u32;
            let col = (idx % self.box_cols as usize) as u32;
            boxes.push((row, col, owner.clone()));
        }
        let resigned = self
            .players
            .iter()
            .enumerate()
            .filter(|(pos, _)| *pos < 32 && self.resigned_mask & (1u32 << pos) != 0)
            .map(|(_, user)| user.clone())
            .collect();
        let player_on_turn = if self.finished {
            None
        } else {
            self.players.get(self.player_on_turn as usize).cloned()
        };
        Some(BoardView {
            box_rows: self.box_rows,
            box_cols: self.box_cols,
            players: self.players.clone(),
            drawn,
            boxes,
            resigned,
            player_on_turn,
            finished: self.finished,
        })
    }
}

/// A Dots and Boxes game as the deterministic fold of its events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game<P> {
    box_rows: u32,
    box_cols: u32,
    /// Named invitees, starter first; defined by the first valid Start.
    named: Vec<P>,
    /// Which named invitees have joined (parallel to `named`; the starter, index
    /// 0, is joined by sending Start).
    named_joined: Vec<bool>,
    /// Named invitees who declined before joining (la-pipopipette: A named
    /// invitee declines before activation): out of `named`, and never able to
    /// join or claim a seat.
    declined: BTreeSet<P>,
    /// Open-seat claimers in claim order.
    seat_claimers: Vec<P>,
    /// Open seats still unclaimed.
    open_seats_remaining: u32,
    /// The resolved turn order, fixed at activation (named joiners in start
    /// order, then open-seat claimers). Empty until the game is active.
    resolved_order: Vec<P>,
    /// The per-move clock in milliseconds, or `None` for no timeout
    /// (la-pipopipette: Optional per-move clock).
    move_timeout_ms: Option<u32>,
    /// The server-accept time of the last game event while active, from which the
    /// move clock is measured.
    clock_anchor_ms: i64,
    /// Whether a valid Start has defined this game.
    defined: bool,
    /// Whether every named invitee has joined and every open seat is claimed, or
    /// the starter began early.
    active: bool,
    /// Whether the game ever became active. A game that finishes without ever
    /// activating was cancelled (a pre-active resign) and has no contest.
    activated_ever: bool,
    /// Whether the game is over.
    finished: bool,
    /// Whether a player's removal from the hidden game group ended it.
    voided: bool,
    /// Claimed edges.
    drawn: BTreeSet<Edge>,
    /// Claimed boxes keyed by `(row, col)`.
    boxes: BTreeMap<(u32, u32), P>,
    /// Resigned/dropped players.
    resigned: BTreeSet<P>,
    /// Index into the resolved turn order of the player on turn (meaningful only
    /// when active and not finished).
    turn_index: usize,
    /// The next move number the game expects.
    next_move_number: u32,
    /// The edge and actor of the last valid move; `None` before the first move
    /// and on a game rebuilt from a snapshot until its next move.
    last_move: Option<(Edge, P)>,
}

impl<P: Clone + Ord> Game<P> {
    /// An empty, undefined game.
    fn empty() -> Self {
        Self {
            box_rows: 0,
            box_cols: 0,
            named: Vec::new(),
            named_joined: Vec::new(),
            declined: BTreeSet::new(),
            seat_claimers: Vec::new(),
            open_seats_remaining: 0,
            resolved_order: Vec::new(),
            move_timeout_ms: None,
            clock_anchor_ms: 0,
            defined: false,
            active: false,
            activated_ever: false,
            finished: false,
            voided: false,
            drawn: BTreeSet::new(),
            boxes: BTreeMap::new(),
            resigned: BTreeSet::new(),
            turn_index: 0,
            next_move_number: 0,
            last_move: None,
        }
    }

    /// Folds an ordered list of events into a game (la-pipopipette: Two devices
    /// fold to the same board). The order must be the `server_seq` order; this
    /// function adds no ordering of its own.
    pub fn fold(events: &[Event<P>]) -> Self {
        let mut game = Self::empty();
        for event in events {
            game.apply(event);
        }
        game
    }

    /// Applies one event, ignoring any event that breaks the rules
    /// (la-pipopipette: Illegal and duplicate events are ignored, not fatal).
    /// Returns `true` when the event changed the game, `false` when it was
    /// ignored.
    pub fn apply(&mut self, event: &Event<P>) -> bool {
        if self.finished {
            return false;
        }
        let changed = match &event.kind {
            EventKind::Start {
                box_rows,
                box_cols,
                players,
                open_seats,
                move_timeout_ms,
            } => self.apply_start(
                &event.actor,
                *box_rows,
                *box_cols,
                players,
                *open_seats,
                *move_timeout_ms,
            ),
            EventKind::Join => self.apply_join(&event.actor),
            EventKind::Begin => self.apply_begin(&event.actor),
            EventKind::Move { move_number, edge } => {
                self.apply_move(&event.actor, *move_number, *edge)
            }
            EventKind::Resign => self.apply_resign(&event.actor),
            EventKind::Timeout => self.apply_timeout(&event.actor, event.accepted_at_ms),
            EventKind::Removed => self.apply_removed(&event.actor),
        };
        // The move clock is measured from the last game event while the game is
        // live: any event that takes effect while (or that makes the game) active
        // resets the anchor to its server-accept time (la-pipopipette: Optional
        // per-move clock). The fold ignores the time otherwise.
        if changed && self.active && !self.finished {
            self.clock_anchor_ms = event.accepted_at_ms;
        }
        changed
    }

    fn apply_start(
        &mut self,
        actor: &P,
        box_rows: u32,
        box_cols: u32,
        players: &[P],
        open_seats: u32,
        move_timeout_ms: u32,
    ) -> bool {
        // Only the first valid Start defines the game.
        if self.defined {
            return false;
        }
        if !protocol::games::box_grid_in_bounds(box_rows, box_cols) {
            return false;
        }
        // The starter must be the first named player (la-pipopipette: turn order
        // begins with the starter). A Start whose actor is not players[0] is
        // malformed and ignored.
        match players.first() {
            Some(first) if first == actor => {}
            _ => return false,
        }
        // Named players must be distinct.
        let mut seen = BTreeSet::new();
        if !players.iter().all(|p| seen.insert(p)) {
            return false;
        }
        let named_count = u32::try_from(players.len()).unwrap_or(u32::MAX);
        let total = named_count.saturating_add(open_seats);
        if !protocol::games::player_count_in_bounds(total) {
            return false;
        }
        self.box_rows = box_rows;
        self.box_cols = box_cols;
        self.named = players.to_vec();
        self.named_joined = vec![false; players.len()];
        if let Some(first) = self.named_joined.first_mut() {
            *first = true; // the starter is joined by sending Start.
        }
        self.open_seats_remaining = open_seats;
        self.move_timeout_ms = (move_timeout_ms > 0).then_some(move_timeout_ms);
        self.defined = true;
        self.recompute_activation();
        true
    }

    fn apply_join(&mut self, actor: &P) -> bool {
        if !self.defined || self.active || self.declined.contains(actor) {
            // Joins only matter while assembling the roster, and a declined
            // invitee's seat is closed.
            return false;
        }
        // A named invitee accepting.
        if let Some(idx) = self.named.iter().position(|p| p == actor) {
            if self.named_joined.get(idx).copied().unwrap_or(true) {
                return false; // already joined.
            }
            if let Some(slot) = self.named_joined.get_mut(idx) {
                *slot = true;
            }
            self.recompute_activation();
            return true;
        }
        // An open-seat claim, first-come, by a member not already in the roster.
        if self.open_seats_remaining == 0 || self.seat_claimers.iter().any(|p| p == actor) {
            return false;
        }
        self.seat_claimers.push(actor.clone());
        self.open_seats_remaining -= 1;
        self.recompute_activation();
        true
    }

    /// The starter begins the game early (la-pipopipette: Starter starts early
    /// and closes the seats). Ignored unless the actor is the starter and at
    /// least two players have joined; it closes every remaining invite and open
    /// seat and activates the game with the players present.
    fn apply_begin(&mut self, actor: &P) -> bool {
        if !self.defined || self.active || self.finished {
            return false;
        }
        if self.named.first().is_none_or(|starter| starter != actor) {
            return false; // only the starter may begin.
        }
        let order = self.joined_order();
        if order.len() < 2 {
            return false; // below the two-player floor.
        }
        self.open_seats_remaining = 0;
        self.resolved_order = order;
        self.active = true;
        self.activated_ever = true;
        self.turn_index = 0;
        true
    }

    fn apply_move(&mut self, actor: &P, move_number: u32, edge: Edge) -> bool {
        if !self.active || self.finished {
            return false;
        }
        if move_number != self.next_move_number {
            return false; // repeats or skips a move number.
        }
        let order = self.turn_order();
        let Some(on_turn) = order.get(self.turn_index) else {
            return false;
        };
        if on_turn != actor {
            return false; // out of turn, or from a non-player.
        }
        if !self.edge_in_bounds(edge) || self.drawn.contains(&edge) {
            return false; // out of bounds or already drawn.
        }
        self.drawn.insert(edge);
        self.last_move = Some((edge, actor.clone()));
        self.next_move_number = self.next_move_number.saturating_add(1);
        let captured = self.claim_completed_boxes(edge, actor);
        if self.board_full() {
            self.finish();
        } else if captured == 0 {
            self.advance_turn();
        }
        // On a capture the same player moves again: the pointer does not advance.
        true
    }

    fn apply_resign(&mut self, actor: &P) -> bool {
        if !self.defined {
            return false;
        }
        if !self.active {
            // Before activation, only the starter can cancel the game.
            if self.named.first().is_some_and(|starter| starter == actor) {
                self.finished = true;
                return true;
            }
            return self.decline(actor);
        }
        if self.resigned.contains(actor) {
            return false;
        }
        let order = self.turn_order();
        if !order.iter().any(|p| p == actor) {
            return false; // not a player.
        }
        let was_on_turn = order.get(self.turn_index).is_some_and(|p| p == actor);
        self.resigned.insert(actor.clone());
        if self.active_player_count() < 2 {
            self.finish();
        } else if was_on_turn {
            self.advance_turn();
        }
        true
    }

    /// hidden-game-groups: Removal from a game group never decides a game. The
    /// actor's user left the hidden game group: a game they still take part in
    /// (a player not resigned, or while it assembles a named invitee or a seat
    /// claimer) ends void. Every later event, a timeout claim included, is then
    /// ignored, so the removal gap never counts against them.
    fn apply_removed(&mut self, actor: &P) -> bool {
        if !self.defined || self.finished {
            return false;
        }
        let taking_part = if self.active {
            self.resolved_order.iter().any(|p| p == actor) && !self.resigned.contains(actor)
        } else {
            self.named.iter().any(|p| p == actor) || self.seat_claimers.iter().any(|p| p == actor)
        };
        if !taking_part {
            return false;
        }
        self.finished = true;
        self.voided = true;
        true
    }

    /// Reports the on-turn player's move-clock expiry (la-pipopipette: Optional
    /// per-move clock). Valid only while active, with a clock set, once the
    /// server-accept interval since the last game event meets it; the on-turn
    /// player is then treated as resigned. A premature claim is ignored, so no
    /// device resigns a player on its local clock alone.
    fn apply_timeout(&mut self, actor: &P, at: i64) -> bool {
        if !self.active || self.finished {
            return false;
        }
        let Some(timeout) = self.move_timeout_ms else {
            return false; // no clock set.
        };
        let order = self.turn_order();
        // Any player may report it, but a non-player (spectator) may not.
        if !order
            .iter()
            .any(|p| p == actor && !self.resigned.contains(p))
        {
            return false;
        }
        if at.saturating_sub(self.clock_anchor_ms) < i64::from(timeout) {
            return false; // before the deadline by server accept times.
        }
        let Some(on_turn) = order.get(self.turn_index).cloned() else {
            return false;
        };
        self.resigned.insert(on_turn);
        if self.active_player_count() < 2 {
            self.finish();
        } else {
            self.advance_turn();
        }
        true
    }

    /// The players who have joined, in turn order: named invitees who joined in
    /// start order, then open-seat claimers in claim order. This is the resolved
    /// roster at activation; an un-joined named invitee is excluded (it matters
    /// only for an early `Begin`, since a full-roster activation has them all).
    /// la-pipopipette: A named invitee declines before activation. A named
    /// invitee, joined or not, closes their seat; the game is cancelled when
    /// fewer than two players can still take part, else it may now activate.
    fn decline(&mut self, actor: &P) -> bool {
        let Some(idx) = self.named.iter().position(|p| p == actor) else {
            return false;
        };
        self.named.remove(idx);
        self.named_joined.remove(idx);
        self.declined.insert(actor.clone());
        let possible = self.named.len()
            + self.seat_claimers.len()
            + usize::try_from(self.open_seats_remaining).unwrap_or(usize::MAX);
        if possible < 2 {
            self.finished = true;
        } else {
            self.recompute_activation();
        }
        true
    }

    fn joined_order(&self) -> Vec<P> {
        let mut order: Vec<P> = self
            .named
            .iter()
            .enumerate()
            .filter(|(i, _)| self.named_joined.get(*i).copied().unwrap_or(false))
            .map(|(_, p)| p.clone())
            .collect();
        order.extend(self.seat_claimers.iter().cloned());
        order
    }

    /// The resolved turn order: the fixed roster once active, else the
    /// provisional named-plus-claimers list while the roster is assembling.
    fn turn_order(&self) -> Vec<P> {
        if self.active {
            return self.resolved_order.clone();
        }
        let mut order = self.named.clone();
        order.extend(self.seat_claimers.iter().cloned());
        order
    }

    fn recompute_activation(&mut self) {
        if self.active || self.finished {
            return;
        }
        let all_named_joined = self.named_joined.iter().all(|joined| *joined);
        let seats_full = self.open_seats_remaining == 0;
        if all_named_joined && seats_full {
            let order = self.joined_order();
            // The resolved roster must still be a valid player count.
            let count = u32::try_from(order.len()).unwrap_or(u32::MAX);
            if protocol::games::player_count_in_bounds(count) {
                self.resolved_order = order;
                self.active = true;
                self.activated_ever = true;
                self.turn_index = 0;
            }
        }
    }

    fn edge_in_bounds(&self, edge: Edge) -> bool {
        match edge.orientation {
            Orientation::Horizontal => edge.row <= self.box_rows && edge.col < self.box_cols,
            Orientation::Vertical => edge.row < self.box_rows && edge.col <= self.box_cols,
        }
    }

    /// The four edges that bound box `(br, bc)`.
    fn box_edges(br: u32, bc: u32) -> [Edge; 4] {
        [
            Edge::horizontal(br, bc),     // top
            Edge::horizontal(br + 1, bc), // bottom
            Edge::vertical(br, bc),       // left
            Edge::vertical(br, bc + 1),   // right
        ]
    }

    /// Credits to `actor` any box that `edge` just completed (0, 1 or 2) and
    /// returns how many (la-pipopipette: One edge closing two boxes credits both).
    fn claim_completed_boxes(&mut self, edge: Edge, actor: &P) -> u32 {
        let mut captured = 0;
        for (br, bc) in self.boxes_touching(edge) {
            if self.boxes.contains_key(&(br, bc)) {
                continue;
            }
            if Self::box_edges(br, bc)
                .iter()
                .all(|e| self.drawn.contains(e))
            {
                self.boxes.insert((br, bc), actor.clone());
                captured += 1;
            }
        }
        captured
    }

    /// The boxes that an edge borders (one on a border edge, two inside).
    fn boxes_touching(&self, edge: Edge) -> Vec<(u32, u32)> {
        let mut out = Vec::with_capacity(2);
        match edge.orientation {
            Orientation::Horizontal => {
                // Box above: (row-1, col); box below: (row, col).
                if edge.row > 0 {
                    out.push((edge.row - 1, edge.col));
                }
                if edge.row < self.box_rows {
                    out.push((edge.row, edge.col));
                }
            }
            Orientation::Vertical => {
                // Box left: (row, col-1); box right: (row, col).
                if edge.col > 0 {
                    out.push((edge.row, edge.col - 1));
                }
                if edge.col < self.box_cols {
                    out.push((edge.row, edge.col));
                }
            }
        }
        out
    }

    fn board_full(&self) -> bool {
        self.drawn.len() as u64 == self.total_edges()
    }

    fn total_edges(&self) -> u64 {
        let rows = u64::from(self.box_rows);
        let cols = u64::from(self.box_cols);
        (rows + 1) * cols + rows * (cols + 1)
    }

    fn active_player_count(&self) -> usize {
        self.turn_order()
            .iter()
            .filter(|p| !self.resigned.contains(*p))
            .count()
    }

    fn advance_turn(&mut self) {
        let order = self.turn_order();
        let n = order.len();
        if n == 0 {
            return;
        }
        let mut i = self.turn_index;
        for _ in 0..n {
            i = (i + 1) % n;
            if let Some(player) = order.get(i)
                && !self.resigned.contains(player)
            {
                self.turn_index = i;
                return;
            }
        }
    }

    fn finish(&mut self) {
        self.finished = true;
    }

    /// The player whose turn it is, or `None` when the game is not active or is
    /// finished.
    pub fn player_on_turn(&self) -> Option<P> {
        if !self.active || self.finished {
            return None;
        }
        self.turn_order().get(self.turn_index).cloned()
    }

    /// Whether the game has become active (roster full).
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Whether the game is over.
    pub fn is_finished(&self) -> bool {
        self.finished
    }

    /// Whether a valid Start has defined this game.
    pub fn is_defined(&self) -> bool {
        self.defined
    }

    /// Whether the game is defined, not yet active and not finished: it is still
    /// gathering its roster.
    pub fn is_waiting(&self) -> bool {
        self.defined && !self.active && !self.finished
    }

    /// The starter (the first named player), or `None` before any Start.
    pub fn starter(&self) -> Option<P> {
        self.named.first().cloned()
    }

    /// How many players have joined so far (the starter, joined invitees and
    /// open-seat claimers).
    pub fn joined_count(&self) -> usize {
        self.joined_order().len()
    }

    /// Open seats still unclaimed.
    pub fn open_seats_remaining(&self) -> u32 {
        self.open_seats_remaining
    }

    /// Whether `user` is a named invitee other than the starter (la-pipopipette:
    /// A named invitee declines before activation).
    pub fn is_named_invitee(&self, user: &P) -> bool {
        self.named.iter().skip(1).any(|p| p == user)
    }

    /// Whether `user` may still join this game: a named invitee who has not yet
    /// joined, or any member not already in the roster while an open seat remains
    /// (la-pipopipette: Joining and activation). Never once active or finished.
    pub fn can_join(&self, user: &P) -> bool {
        if !self.is_waiting() || self.declined.contains(user) {
            return false;
        }
        if let Some(idx) = self.named.iter().position(|p| p == user) {
            return !self.named_joined.get(idx).copied().unwrap_or(true);
        }
        self.open_seats_remaining > 0 && !self.seat_claimers.iter().any(|p| p == user)
    }

    /// Whether `user` may begin the game early now: the starter, while waiting,
    /// with at least two players joined (la-pipopipette: Joining and activation).
    pub fn can_begin(&self, user: &P) -> bool {
        self.is_waiting()
            && self.named.first().is_some_and(|starter| starter == user)
            && self.joined_count() >= 2
    }

    /// The per-move clock in milliseconds, or `None` when the game has no timeout.
    pub fn move_timeout_ms(&self) -> Option<u32> {
        self.move_timeout_ms
    }

    /// The server-accept-time deadline (Unix ms) for the current move when a
    /// clock is set and the game is live, else `None`. A UI counts down to it for
    /// display and may report a `Timeout` once past; the fold still validates the
    /// timeout by accept times, never a local clock.
    pub fn turn_deadline_ms(&self) -> Option<i64> {
        if !self.active || self.finished {
            return None;
        }
        self.move_timeout_ms
            .map(|t| self.clock_anchor_ms.saturating_add(i64::from(t)))
    }

    /// The edge and actor of the last valid move, if this fold saw one.
    pub fn last_move(&self) -> Option<(Edge, &P)> {
        self.last_move.as_ref().map(|(edge, actor)| (*edge, actor))
    }

    /// The next move number the game expects.
    pub fn next_move_number(&self) -> u32 {
        self.next_move_number
    }

    /// Each player's box count, in turn order.
    pub fn scores(&self) -> Vec<(P, u32)> {
        self.turn_order()
            .into_iter()
            .map(|player| {
                let count = self
                    .boxes
                    .values()
                    .filter(|owner| **owner == player)
                    .count();
                (player, u32::try_from(count).unwrap_or(u32::MAX))
            })
            .collect()
    }

    /// The result of a finished game, or `None` while it is still running
    /// (la-pipopipette: Finishing a game and declaring the result).
    pub fn result(&self) -> Option<GameResult<P>> {
        if !self.finished {
            return None;
        }
        if self.voided {
            return Some(GameResult::Void);
        }
        // A game that finished without ever activating was cancelled before play.
        if !self.activated_ever {
            return Some(GameResult::NoContest);
        }
        // Ended by attrition: one active player outlasting the rest wins outright,
        // even at zero boxes (la-pipopipette: Resign ends a two-player game).
        let active: Vec<P> = self
            .turn_order()
            .into_iter()
            .filter(|p| !self.resigned.contains(p))
            .collect();
        if let [only] = active.as_slice() {
            return Some(GameResult::Winner(only.clone()));
        }
        // Otherwise (a full board, or every player gone) the leader by boxes wins,
        // a shared top count being a tie.
        let scores = self.scores();
        let top = scores.iter().map(|(_, count)| *count).max().unwrap_or(0);
        let leaders: Vec<P> = scores
            .into_iter()
            .filter(|(_, count)| *count == top)
            .map(|(player, _)| player)
            .collect();
        match leaders.as_slice() {
            [single] => Some(GameResult::Winner(single.clone())),
            _ => Some(GameResult::Tie(leaders)),
        }
    }

    /// The legal moves for the player on turn: every undrawn, in-bounds edge
    /// (la-pipopipette: Game engine is pure and deterministic — the seam a future
    /// AI opponent uses). Empty when the game is not active or is finished. The
    /// engine lists them; it never chooses one.
    pub fn legal_moves(&self) -> Vec<Edge> {
        if !self.active || self.finished {
            return Vec::new();
        }
        let mut moves = Vec::new();
        for row in 0..=self.box_rows {
            for col in 0..self.box_cols {
                let edge = Edge::horizontal(row, col);
                if !self.drawn.contains(&edge) {
                    moves.push(edge);
                }
            }
        }
        for row in 0..self.box_rows {
            for col in 0..=self.box_cols {
                let edge = Edge::vertical(row, col);
                if !self.drawn.contains(&edge) {
                    moves.push(edge);
                }
            }
        }
        moves
    }

    /// The board as a self-contained snapshot (la-pipopipette: Late and re-added
    /// devices reconstruct from a snapshot). Only meaningful once the game is
    /// active.
    pub fn view(&self) -> BoardView<P> {
        let order = self.turn_order();
        let resigned: Vec<P> = order
            .iter()
            .filter(|p| self.resigned.contains(*p))
            .cloned()
            .collect();
        BoardView {
            box_rows: self.box_rows,
            box_cols: self.box_cols,
            players: order,
            drawn: self.drawn.iter().copied().collect(),
            boxes: self
                .boxes
                .iter()
                .map(|((row, col), owner)| (*row, *col, owner.clone()))
                .collect(),
            resigned,
            player_on_turn: self.player_on_turn(),
            finished: self.finished,
        }
    }

    /// Rebuilds a game from a single move's snapshot, so a device that lacks the
    /// prior log can render and continue it (la-pipopipette: Newly linked device
    /// rebuilds from one move). `next_move_number` is the snapshot move's
    /// `move_number` plus one. The rebuilt game is active (a move had been made)
    /// unless the snapshot marks it finished, and does not need the `GameStart`.
    pub fn from_snapshot(view: &BoardView<P>, next_move_number: u32) -> Self {
        let mut game = Self::empty();
        game.box_rows = view.box_rows;
        game.box_cols = view.box_cols;
        game.named = view.players.clone();
        game.named_joined = vec![true; view.players.len()];
        game.resolved_order = view.players.clone();
        game.open_seats_remaining = 0;
        // The snapshot carries no clock (la-pipopipette: the reconstruction
        // snapshot lists no timeout), so a device rebuilt from one move does not
        // originate or confirm a timeout; it still folds moves and resigns.
        game.move_timeout_ms = None;
        game.defined = true;
        game.active = true;
        game.activated_ever = true;
        game.finished = view.finished;
        game.drawn = view.drawn.iter().copied().collect();
        game.boxes = view
            .boxes
            .iter()
            .map(|(row, col, owner)| ((*row, *col), owner.clone()))
            .collect();
        game.resigned = view.resigned.iter().cloned().collect();
        game.next_move_number = next_move_number;
        game.turn_index = match &view.player_on_turn {
            Some(player) => view.players.iter().position(|p| p == player).unwrap_or(0),
            None => 0,
        };
        game
    }
}
