//! `refereed` as a library: the game referee daemon's push policy (change
//! `referee-game-push`) and its judging of Vyrds games (change `vyrds-games`), so
//! its tests drive them with a fake notifier. The
//! binary (`main.rs`) wires it to the device core, the score store and the
//! notifier's `game.sock`.

#![forbid(unsafe_code)]

pub mod game_push;
pub mod vyrds;
