//! The terminal client's testable core (native-clients D6): the UI state and
//! its pure reducer ([`app`]) and the rendering ([`ui`]). The binary
//! (`src/main.rs`) owns the [`client::Client`] and the event loop; everything
//! here is `Client`-free so the reducer's tests run without a server.

#![forbid(unsafe_code)]

pub mod app;
pub mod ui;
