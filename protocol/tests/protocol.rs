// Single integration-test binary for the protocol crate (test-build-speed R3/D2):
// each former tests/<area>.rs is now a module under tests/protocol/, so a protocol
// edit relinks ONE binary instead of one per file. #[path] is needed because a
// crate-root file resolves `mod x` in its own dir, not a subdir. // spec: tags
// stay on the test fns inside each module.

#[path = "support/mod.rs"]
mod support;

#[path = "protocol/account_deletion.rs"]
mod account_deletion;
#[path = "protocol/activity_pet.rs"]
mod activity_pet;
#[path = "protocol/admin_roles.rs"]
mod admin_roles;
#[path = "protocol/audio.rs"]
mod audio;
#[path = "protocol/blob_store.rs"]
mod blob_store;
#[path = "protocol/cards.rs"]
mod cards;
#[path = "protocol/channels.rs"]
mod channels;
#[path = "protocol/device_history_sync.rs"]
mod device_history_sync;
#[path = "protocol/device_identity.rs"]
mod device_identity;
#[path = "protocol/device_pause.rs"]
mod device_pause;
#[path = "protocol/dms.rs"]
mod dms;
#[path = "protocol/game_push.rs"]
mod game_push;
#[path = "protocol/games.rs"]
mod games;
#[path = "protocol/group_membership.rs"]
mod group_membership;
#[path = "protocol/group_roster.rs"]
mod group_roster;
#[path = "protocol/hidden_game_groups.rs"]
mod hidden_game_groups;
#[path = "protocol/invite_proof.rs"]
mod invite_proof;
#[path = "protocol/invite_verified_identity.rs"]
mod invite_verified_identity;
#[path = "protocol/key_directory.rs"]
mod key_directory;
#[path = "protocol/message_content.rs"]
mod message_content;
#[path = "protocol/message_deletion.rs"]
mod message_deletion;
#[path = "protocol/message_padding.rs"]
mod message_padding;
#[path = "protocol/named_groups.rs"]
mod named_groups;
#[path = "protocol/photo_sticker.rs"]
mod photo_sticker;
#[path = "protocol/presence.rs"]
mod presence;
#[path = "protocol/push_notifier.rs"]
mod push_notifier;
#[path = "protocol/read_state_sync.rs"]
mod read_state_sync;
#[path = "protocol/self_rejoin.rs"]
mod self_rejoin;
#[path = "protocol/server_federation.rs"]
mod server_federation;
#[path = "protocol/service_accounts.rs"]
mod service_accounts;
#[path = "protocol/sticker_library.rs"]
mod sticker_library;
#[path = "protocol/tls_key_rotation.rs"]
mod tls_key_rotation;
#[path = "protocol/video.rs"]
mod video;
#[path = "protocol/video_sticker.rs"]
mod video_sticker;
#[path = "protocol/vyrds_games.rs"]
mod vyrds_games;
#[path = "protocol/wire_transport.rs"]
mod wire_transport;
