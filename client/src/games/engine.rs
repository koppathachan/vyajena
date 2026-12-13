//! la-pipopipette: the pure Dots and Boxes engine (change `la-pipopipette`).
//!
//! A game is the fold of its ordered events (la-pipopipette: A game is its
//! encrypted event log). This module is that fold: a pure function from an
//! ordered list of resolved events to a board state, with **no I/O, no clock and
//! no randomness** (la-pipopipette: Game engine is pure and deterministic). Every
//! device that holds the same events computes the identical board, turn and
//! result.
//!
//! The engine works on resolved events: the caller (the core store) turns each
//! inbound `GameEvent` into an [`Event`] whose `actor` is the sending device's
//! user (la-pipopipette: Illegal and duplicate events are ignored — the player is
//! the sender), orders them by `server_seq`, and folds them here. Membership
//! drop-out (a removed member, a closed DM) is supplied as a [`EventKind::Resign`]
//! for that user, synthesized by the store with no message sent.

use std::collections::{BTreeMap, BTreeSet};

use crate::events::UserId;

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

/// What one game event does, with its actor already resolved to a user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// Define the board and the named roster. Only the first valid Start for a
    /// game takes effect (la-pipopipette: Starting a game).
    Start {
        /// Boxes vertically.
        box_rows: u32,
        /// Boxes horizontally.
        box_cols: u32,
        /// Named invitees in turn order, the starter first (may be empty).
        players: Vec<UserId>,
        /// Open seats any conversation member may claim.
        open_seats: u32,
    },
    /// The actor confirms participation: a named invitee accepting, or any member
    /// claiming an open seat first-come (la-pipopipette: Joining and activation).
    Join,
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
}

/// One resolved game event: who did it and what.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// The sending device's user.
    pub actor: UserId,
    /// The action.
    pub kind: EventKind,
}

/// The outcome of a finished game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameResult {
    /// One player had the most boxes.
    Winner(UserId),
    /// Two or more players shared the top box count.
    Tie(Vec<UserId>),
    /// The game ended with no moves played (cancelled before activation).
    NoContest,
}

/// A self-contained board snapshot, the engine's view of `vyajena.v1.GameState`
/// (la-pipopipette: Late and re-added devices reconstruct from a snapshot). The
/// store maps it to and from the proto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardView {
    /// Boxes vertically.
    pub box_rows: u32,
    /// Boxes horizontally.
    pub box_cols: u32,
    /// The resolved turn order.
    pub players: Vec<UserId>,
    /// Every claimed edge.
    pub drawn: Vec<Edge>,
    /// Every claimed box: `(row, col, owner)`.
    pub boxes: Vec<(u32, u32, UserId)>,
    /// Players who have resigned or dropped out.
    pub resigned: Vec<UserId>,
    /// Whose turn it is; `None` when the game is finished.
    pub player_on_turn: Option<UserId>,
    /// Whether the game is over.
    pub finished: bool,
}

/// A Dots and Boxes game as the deterministic fold of its events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    box_rows: u32,
    box_cols: u32,
    /// Named invitees, starter first; defined by the first valid Start.
    named: Vec<UserId>,
    /// Which named invitees have joined (parallel to `named`; the starter, index
    /// 0, is joined by sending Start).
    named_joined: Vec<bool>,
    /// Open-seat claimers in claim order.
    seat_claimers: Vec<UserId>,
    /// Open seats still unclaimed.
    open_seats_remaining: u32,
    /// Whether a valid Start has defined this game.
    defined: bool,
    /// Whether every named invitee has joined and every open seat is claimed.
    active: bool,
    /// Whether the game ever became active. A game that finishes without ever
    /// activating was cancelled (a pre-active resign) and has no contest.
    activated_ever: bool,
    /// Whether the game is over.
    finished: bool,
    /// Claimed edges.
    drawn: BTreeSet<Edge>,
    /// Claimed boxes keyed by `(row, col)`.
    boxes: BTreeMap<(u32, u32), UserId>,
    /// Resigned/dropped players.
    resigned: BTreeSet<UserId>,
    /// Index into the resolved turn order of the player on turn (meaningful only
    /// when active and not finished).
    turn_index: usize,
    /// The next move number the game expects.
    next_move_number: u32,
}

impl Game {
    /// An empty, undefined game.
    fn empty() -> Self {
        Self {
            box_rows: 0,
            box_cols: 0,
            named: Vec::new(),
            named_joined: Vec::new(),
            seat_claimers: Vec::new(),
            open_seats_remaining: 0,
            defined: false,
            active: false,
            activated_ever: false,
            finished: false,
            drawn: BTreeSet::new(),
            boxes: BTreeMap::new(),
            resigned: BTreeSet::new(),
            turn_index: 0,
            next_move_number: 0,
        }
    }

    /// Folds an ordered list of events into a game (la-pipopipette: Two devices
    /// fold to the same board). The order must be the `server_seq` order; this
    /// function adds no ordering of its own.
    pub fn fold(events: &[Event]) -> Self {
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
    pub fn apply(&mut self, event: &Event) -> bool {
        if self.finished {
            return false;
        }
        match &event.kind {
            EventKind::Start {
                box_rows,
                box_cols,
                players,
                open_seats,
            } => self.apply_start(&event.actor, *box_rows, *box_cols, players, *open_seats),
            EventKind::Join => self.apply_join(&event.actor),
            EventKind::Move { move_number, edge } => {
                self.apply_move(&event.actor, *move_number, *edge)
            }
            EventKind::Resign => self.apply_resign(&event.actor),
        }
    }

    fn apply_start(
        &mut self,
        actor: &UserId,
        box_rows: u32,
        box_cols: u32,
        players: &[UserId],
        open_seats: u32,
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
        self.defined = true;
        self.recompute_activation();
        true
    }

    fn apply_join(&mut self, actor: &UserId) -> bool {
        if !self.defined || self.active {
            // Joins only matter while assembling the roster.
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

    fn apply_move(&mut self, actor: &UserId, move_number: u32, edge: Edge) -> bool {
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

    fn apply_resign(&mut self, actor: &UserId) -> bool {
        if !self.defined {
            return false;
        }
        if !self.active {
            // Before activation, only the starter can cancel the game.
            if self.named.first().is_some_and(|starter| starter == actor) {
                self.finished = true;
                return true;
            }
            // A named invitee declining before activation: record it so the game
            // can never wrongly activate, but it is not a player yet.
            return false;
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

    /// The resolved turn order: named invitees in start order, then open-seat
    /// claimers in claim order (la-pipopipette: Joining and activation).
    fn turn_order(&self) -> Vec<UserId> {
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
            // The resolved roster must still be a valid player count.
            let count = u32::try_from(self.turn_order().len()).unwrap_or(u32::MAX);
            if protocol::games::player_count_in_bounds(count) {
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
    fn claim_completed_boxes(&mut self, edge: Edge, actor: &UserId) -> u32 {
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
            if let Some(player) = order.get(i) {
                if !self.resigned.contains(player) {
                    self.turn_index = i;
                    return;
                }
            }
        }
    }

    fn finish(&mut self) {
        self.finished = true;
    }

    /// The player whose turn it is, or `None` when the game is not active or is
    /// finished.
    pub fn player_on_turn(&self) -> Option<UserId> {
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

    /// The next move number the game expects.
    pub fn next_move_number(&self) -> u32 {
        self.next_move_number
    }

    /// Each player's box count, in turn order.
    pub fn scores(&self) -> Vec<(UserId, u32)> {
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
    pub fn result(&self) -> Option<GameResult> {
        if !self.finished {
            return None;
        }
        // A game that finished without ever activating was cancelled before play.
        if !self.activated_ever {
            return Some(GameResult::NoContest);
        }
        // Ended by attrition: one active player outlasting the rest wins outright,
        // even at zero boxes (la-pipopipette: Resign ends a two-player game).
        let active: Vec<UserId> = self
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
        let leaders: Vec<UserId> = scores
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
    pub fn view(&self) -> BoardView {
        let order = self.turn_order();
        let resigned: Vec<UserId> = order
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
    pub fn from_snapshot(view: &BoardView, next_move_number: u32) -> Self {
        let mut game = Self::empty();
        game.box_rows = view.box_rows;
        game.box_cols = view.box_cols;
        game.named = view.players.clone();
        game.named_joined = vec![true; view.players.len()];
        game.open_seats_remaining = 0;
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
