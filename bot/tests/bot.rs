//! The bot crate's end-to-end tests: each starts the real server in-process
//! (via `support`, which includes the client tests' harness) and drives one or
//! more bots through it (native-clients). Shared helpers live once here as
//! `mod support`, used as `crate::support`.

mod support;

#[path = "bot/exit_codes.rs"]
mod exit_codes;
#[path = "bot/harness.rs"]
mod harness;
#[path = "bot/images.rs"]
mod images;
#[path = "bot/membership.rs"]
mod membership;
#[path = "bot/messaging.rs"]
mod messaging;
#[path = "bot/no_content.rs"]
mod no_content;
#[path = "bot/signup.rs"]
mod signup;
#[path = "bot/thin_and_keys.rs"]
mod thin_and_keys;
