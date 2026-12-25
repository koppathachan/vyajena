//! vyrds-games: the referee's side of Vyrds, a chat-carried game (change
//! `vyrds-games`). The Vyrds crates are imported only in this folder
//! (vyrds-games: Vyrds payloads are bytes to vyajena).
//!
//! - [`rules`] reads the ruleset and the word lists the judge plays by.
//! - [`judge`] decides, with no I/O: it opens a game, deals, and judges each
//!   request with the Vyrds referee library.
//! - [`parts`] says which devices get a sealed part and splits an answer
//!   over bodies that fit a message.
//! - [`sweep`] is the wiring: it reads the referee's own core, stores what
//!   the judge decided and sends the answers.

pub mod judge;
pub mod parts;
pub mod rules;
mod serve;

pub use rules::{Rules, RulesError};
pub use serve::{Turned, VyrdsError, push_turns, sweep};
