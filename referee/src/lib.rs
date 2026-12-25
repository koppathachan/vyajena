//! The game referee's persistent state (change `game-referee`, design D4).
//!
//! A game in vyajena is the deterministic fold of its `GameEvent` log; every
//! device computes the board, turn and result and then *discards* the result.
//! The referee is the one long-lived member that **keeps** what clients throw
//! away. This crate is its store, and nothing else: it is transport-agnostic and
//! has no networking, no MLS and no connection layer (the referee's connection
//! layer is blocked on federation and out of scope here).
//!
//! The store holds two tables the device core has no equivalent of:
//!
//! - `result`: one row per finished game per player — that player's final box
//!   score and the game outcome (win / tie / loss);
//! - `player_stats`: the running leaderboard — per player, per game kind, the
//!   win / loss / tie tallies and a reserved `rating`.
//!
//! Since change `referee-game-push` it also keeps the push store (design D14):
//! the referee's HPKE key pairs, each device's registration, each user's
//! setting and mute bits, the hellos sent and each game's push cursor.
//!
//! Since change `vyrds-games` it also keeps what the referee judges Vyrds games
//! from: each device's Vyrds key, and per game the seed, the seat keys, the
//! accepted moves and the requests already answered, as plain bytes it does
//! not read.
//!
//! Writing a finished game is idempotent, keyed on the game id: re-folding and
//! re-applying the same finished game (after a redelivery or a restart) never
//! double-counts it.

#![forbid(unsafe_code)]

mod store;

pub use store::{
    FinishedGame, Outcome, PlayerResult, PlayerStats, PushRegistration, RefereeKeyRow,
    SCHEMA_VERSION, SentHello, Store, StoreError, StoredResult, VyrdsAnswered, VyrdsDeviceKey,
    VyrdsGameRow, VyrdsMoveRow, VyrdsSeatRow,
};
