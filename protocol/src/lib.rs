//! Rules the server and the device core must agree on that the `vyajena.v1` protos
//! cannot express: limits, counts, timings and signing labels, plus the logic
//! both sides run (device certificate signatures, device ids, the commit
//! authority rule).
//!
//! One module per spec capability in `openspec/specs/`. Each item names the
//! requirement it comes from. No generated code and no OpenMLS types live here:
//! each side decodes protobuf and reads OpenMLS itself, then calls these
//! functions on plain types (server-core design D3). The one exception is the
//! paused list ([`device_pause`]) and the certificates in it: their bytes are part
//! of a group's agreed state, so one parser here reads them for both sides.

#![forbid(unsafe_code)]

pub mod account_deletion;
pub mod activity_pet;
pub mod audio;
pub mod blob_store;
pub mod cards;
pub mod channels;
pub mod device_history_sync;
pub mod device_identity;
pub mod device_pause;
pub mod game_push;
pub mod games;
pub mod group_membership;
pub mod group_roster;
pub mod hidden_game_groups;
pub mod invite_proof;
pub mod invite_verified_identity;
pub mod key_directory;
pub mod message_content;
pub mod message_deletion;
pub mod message_delivery;
pub mod message_padding;
pub mod photo_sticker;
pub mod presence;
pub mod push_notifier;
pub mod read_state_sync;
pub mod self_rejoin;
pub mod server_federation;
pub mod service_accounts;
pub mod sticker_library;
pub mod video;
pub mod video_sticker;
pub mod vyrds_games;
pub mod wire_transport;

/// Seconds in a day, for the day-based durations.
pub(crate) const DAY: u64 = 24 * 60 * 60;
