//! la-pipopipette: in-conversation Dots and Boxes (change `la-pipopipette`).
//!
//! The game rides the existing encrypted message pipeline: each action is one
//! `GameEvent` `Content`, and a game's board is the deterministic fold of its
//! events in `server_seq` order. This feature holds the pure [`engine`] (the
//! fold) and the [`store`] that keys games by `(conversation, game_id)`, resolves
//! each event's actor and roster, and caches the board.

pub mod content;
pub mod engine;
mod exit;
pub mod opt_out;
pub mod view;

pub use content::{DecodedGameEvent, GameAction, GameKind};
pub use engine::{BoardView, Edge, Event, EventKind, Game, GameResult, Orientation, Snapshot};
pub use view::{GameLastMove, GameOutcome, GameScore, GameView};
