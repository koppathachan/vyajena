// Single integration-test binary for the bridge crate's non-peer tests
// (test-build-speed R3/D2). The three host peers app_peer / app_peer_images /
// app_peer_closed_dm stay SEPARATE #[ignore]d binaries — app/integration_test/
// run.sh builds each by `cargo test -p bridge --test <name>`. Shared helpers
// live once here as `mod support` (tests/support/), used as crate::support.

mod support;

#[path = "bridge/admin_recovery.rs"]
mod admin_recovery;
#[path = "bridge/audio.rs"]
mod audio;
#[path = "bridge/chat.rs"]
mod chat;
#[path = "bridge/desktop_macos.rs"]
mod desktop_macos;
#[path = "bridge/dms.rs"]
mod dms;
#[path = "bridge/game_push.rs"]
mod game_push;
#[path = "bridge/join.rs"]
mod join;
#[path = "bridge/logging.rs"]
mod logging;
#[path = "bridge/logout.rs"]
mod logout;
#[path = "bridge/map.rs"]
mod map;
#[path = "bridge/mentions.rs"]
mod mentions;
#[path = "bridge/message_deletion.rs"]
mod message_deletion;
#[path = "bridge/mute.rs"]
mod mute;
#[path = "bridge/named_groups.rs"]
mod named_groups;
#[path = "bridge/notices.rs"]
mod notices;
#[path = "bridge/notifications.rs"]
mod notifications;
#[path = "bridge/pet.rs"]
mod pet;
#[path = "bridge/push.rs"]
mod push;
#[path = "bridge/quiet_devices.rs"]
mod quiet_devices;
#[path = "bridge/review_admin_invite.rs"]
mod review_admin_invite;
#[path = "bridge/spans.rs"]
mod spans;
#[path = "bridge/sticker_library.rs"]
mod sticker_library;
#[path = "bridge/stickers.rs"]
mod stickers;
#[path = "bridge/text_forms.rs"]
mod text_forms;
#[path = "bridge/video.rs"]
mod video;
#[path = "bridge/vyrds_manifests.rs"]
mod vyrds_manifests;
