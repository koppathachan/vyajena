//! vyrds-games: the device's and the referee's side of Vyrds, a chat-carried
//! game (change `vyrds-games`). The Vyrds crates are imported only in this
//! folder (vyrds-games: Vyrds payloads are bytes to vyajena).

mod api;
pub mod device_key;
pub(crate) mod leave;
pub(crate) mod play;
pub mod seal;
pub mod seats;
pub mod table;
pub mod view;
