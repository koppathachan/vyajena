//! la-pipopipette: the `GameEvent` content body, decoded and encoded (change
//! `la-pipopipette`). The bridge between the `vyajena.v1.GameEvent` proto and the
//! engine's plain types. Only the core touches these; the server never sees them.

use crate::events::UserId;
use crate::games::engine::{BoardView, Edge, EventKind, Orientation, Snapshot};
use crate::pb;

/// The length of a `game_id` in bytes (`protocol::games::GAME_ID_LEN`).
pub const GAME_ID_LEN: usize = protocol::games::GAME_ID_LEN;

/// Which game a `GameEvent` belongs to (`GameEvent.kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GameKind {
    /// Pipopipette (`GAME_KIND_DOTS_AND_BOXES`), and every kind this version
    /// does not know.
    #[default]
    Pipopipette,
    /// Vyrds (`GAME_KIND_VYRDS`): the events fill the seats only (vyrds-games:
    /// Seats are filled with the game events).
    Vyrds,
}

/// A decoded `GameEvent`: the game it belongs to and the action taken. The
/// actor is not here — it is the sending device's user, added by the store when
/// the event is folded (la-pipopipette: the player is the sender).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedGameEvent {
    /// The 16-byte game id.
    pub game_id: [u8; GAME_ID_LEN],
    /// Which game the event belongs to.
    pub kind: GameKind,
    /// The action.
    pub action: GameAction,
}

/// One game action, with the move snapshot carried alongside the delta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameAction {
    /// Define the board and roster.
    Start {
        /// Boxes vertically.
        box_rows: u32,
        /// Boxes horizontally.
        box_cols: u32,
        /// Named invitees in turn order, the starter first.
        players: Vec<UserId>,
        /// Open seats to be claimed.
        open_seats: u32,
        /// Optional per-move clock in milliseconds (0 = no timeout).
        move_timeout_ms: u32,
    },
    /// Confirm participation / claim an open seat.
    Join,
    /// The starter begins the game early, closing the remaining seats.
    Begin,
    /// Draw one edge; `snapshot` is the full board after the move, used only to
    /// reconstruct on a device that lacks the prior log.
    Move {
        /// The game's next expected move number.
        move_number: u32,
        /// The edge claimed.
        edge: Edge,
        /// The board after the move, if the snapshot decoded.
        snapshot: Option<BoardView>,
    },
    /// Forfeit the game.
    Resign,
    /// Report the on-turn player's move-clock expiry.
    Timeout,
}

impl GameAction {
    /// The engine [`EventKind`] this action folds as (the move snapshot is not
    /// part of the fold — a device with the log trusts its own replay).
    pub fn to_event_kind(&self) -> EventKind {
        match self {
            GameAction::Start {
                box_rows,
                box_cols,
                players,
                open_seats,
                move_timeout_ms,
            } => EventKind::Start {
                box_rows: *box_rows,
                box_cols: *box_cols,
                players: players.clone(),
                open_seats: *open_seats,
                move_timeout_ms: *move_timeout_ms,
            },
            GameAction::Join => EventKind::Join,
            GameAction::Begin => EventKind::Begin,
            GameAction::Move {
                move_number, edge, ..
            } => EventKind::Move {
                move_number: *move_number,
                edge: *edge,
            },
            GameAction::Resign => EventKind::Resign,
            GameAction::Timeout => EventKind::Timeout,
        }
    }
}

/// Decodes a `GameEvent` body, or `None` when it is malformed (a bad `game_id`,
/// no action, or a move with no valid claimed edge) so the caller shows the
/// unknown-body placeholder (la-pipopipette: Older clients degrade gracefully).
/// An event of `GAME_KIND_VYRDS` is told apart here, before any fold; every
/// other kind is served by the Pipopipette engine.
pub fn decode_game_event(event: pb::GameEvent) -> Option<DecodedGameEvent> {
    let game_id = <[u8; GAME_ID_LEN]>::try_from(event.game_id.as_slice()).ok()?;
    let kind = if event.kind == pb::GameKind::Vyrds as i32 {
        GameKind::Vyrds
    } else {
        GameKind::Pipopipette
    };
    let action = match event.event? {
        pb::game_event::Event::Start(start) => GameAction::Start {
            box_rows: start.box_rows,
            box_cols: start.box_cols,
            players: start.players.iter().map(UserId::from_pb).collect(),
            open_seats: start.open_seats,
            move_timeout_ms: start.move_timeout_ms,
        },
        pb::game_event::Event::Join(_) => GameAction::Join,
        pb::game_event::Event::Begin(_) => GameAction::Begin,
        pb::game_event::Event::Resign(_) => GameAction::Resign,
        pb::game_event::Event::Timeout(_) => GameAction::Timeout,
        pb::game_event::Event::Move(mv) => {
            let edge = decode_edge(mv.claimed_edge?)?;
            GameAction::Move {
                move_number: mv.move_number,
                edge,
                snapshot: mv.snapshot.and_then(decode_board),
            }
        }
    };
    Some(DecodedGameEvent {
        game_id,
        kind,
        action,
    })
}

/// Encodes a `GameEvent` body for sending.
pub fn encode_game_event(event: &DecodedGameEvent) -> pb::GameEvent {
    let inner = match &event.action {
        GameAction::Start {
            box_rows,
            box_cols,
            players,
            open_seats,
            move_timeout_ms,
        } => pb::game_event::Event::Start(pb::GameStart {
            box_rows: *box_rows,
            box_cols: *box_cols,
            players: players.iter().map(UserId::to_pb).collect(),
            open_seats: *open_seats,
            move_timeout_ms: *move_timeout_ms,
        }),
        GameAction::Join => pb::game_event::Event::Join(pb::GameJoin {}),
        GameAction::Begin => pb::game_event::Event::Begin(pb::GameBegin {}),
        GameAction::Resign => pb::game_event::Event::Resign(pb::GameResign {}),
        GameAction::Timeout => pb::game_event::Event::Timeout(pb::GameTimeout {}),
        GameAction::Move {
            move_number,
            edge,
            snapshot,
        } => pb::game_event::Event::Move(pb::GameMove {
            move_number: *move_number,
            claimed_edge: Some(encode_edge(*edge)),
            snapshot: snapshot.as_ref().map(encode_board),
        }),
    };
    pb::GameEvent {
        game_id: event.game_id.to_vec(),
        kind: match event.kind {
            GameKind::Pipopipette => pb::GameKind::DotsAndBoxes,
            GameKind::Vyrds => pb::GameKind::Vyrds,
        } as i32,
        event: Some(inner),
    }
}

fn decode_edge(edge: pb::DotsAndBoxesEdge) -> Option<Edge> {
    let orientation = match pb::dots_and_boxes_edge::Orientation::try_from(edge.orientation).ok()? {
        pb::dots_and_boxes_edge::Orientation::Horizontal => Orientation::Horizontal,
        pb::dots_and_boxes_edge::Orientation::Vertical => Orientation::Vertical,
        pb::dots_and_boxes_edge::Orientation::Unspecified => return None,
    };
    Some(Edge {
        orientation,
        row: edge.row,
        col: edge.col,
    })
}

fn encode_edge(edge: Edge) -> pb::DotsAndBoxesEdge {
    let orientation = match edge.orientation {
        Orientation::Horizontal => pb::dots_and_boxes_edge::Orientation::Horizontal,
        Orientation::Vertical => pb::dots_and_boxes_edge::Orientation::Vertical,
    };
    pb::DotsAndBoxesEdge {
        orientation: orientation as i32,
        row: edge.row,
        col: edge.col,
    }
}

fn decode_board(state: pb::GameState) -> Option<BoardView> {
    Snapshot {
        box_rows: state.box_rows,
        box_cols: state.box_cols,
        players: state.players.iter().map(UserId::from_pb).collect(),
        drawn_edges: state.drawn_edges,
        box_owners: state.box_owners,
        resigned_mask: state.resigned_mask,
        player_on_turn: state.player_on_turn,
        finished: state.finished,
    }
    .to_board()
}

fn encode_board(view: &BoardView) -> pb::GameState {
    let snapshot = view.to_snapshot();
    pb::GameState {
        box_rows: snapshot.box_rows,
        box_cols: snapshot.box_cols,
        players: snapshot.players.iter().map(UserId::to_pb).collect(),
        drawn_edges: snapshot.drawn_edges,
        box_owners: snapshot.box_owners,
        resigned_mask: snapshot.resigned_mask,
        player_on_turn: snapshot.player_on_turn,
        finished: snapshot.finished,
    }
}
