//! la-pipopipette: the pure Dots and Boxes engine (change `la-pipopipette`).
//!
//! The fold itself lives in the standalone [`games_engine`] crate, so the device
//! core and the referee share one source of truth for the rules (game-referee
//! design D3). This module is the core's view of it: the engine's player-id type
//! is bound to the core's [`UserId`](crate::events::UserId), and the public names
//! (`BoardView`, `Edge`, `Event`, `EventKind`, `Game`, `GameResult`,
//! `Orientation`, `Snapshot`) are re-exported unchanged so every call site in the
//! core compiles as before. The fold, validation, scoring and snapshot semantics
//! are the crate's; there is no rule logic here.

use crate::events::UserId;

pub use games_engine::{Edge, Orientation};

/// A resolved game event, bound to the core's [`UserId`].
pub type Event = games_engine::Event<UserId>;
/// What one game event does, bound to the core's [`UserId`].
pub type EventKind = games_engine::EventKind<UserId>;
/// A finished game's outcome, bound to the core's [`UserId`].
pub type GameResult = games_engine::GameResult<UserId>;
/// A self-contained board snapshot, bound to the core's [`UserId`].
pub type BoardView = games_engine::BoardView<UserId>;
/// The compact wire form of a [`BoardView`], bound to the core's [`UserId`].
pub type Snapshot = games_engine::Snapshot<UserId>;
/// A Dots and Boxes game as the fold of its events, bound to the core's [`UserId`].
pub type Game = games_engine::Game<UserId>;
