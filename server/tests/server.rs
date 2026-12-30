// Single integration-test binary for the server crate (test-build-speed R3/D2).
// Former tests/<area>.rs are modules under tests/server/; the shared helpers live
// once here as `mod support` (tests/support/) and `mod push_support` (the push
// crate's fake APNs/FCM servers, push/tests/support/), referenced as
// crate::support / crate::push_support.
// #[path] is needed: a crate-root file resolves `mod x` in its own dir.

#[path = "../../push/tests/support/mod.rs"]
mod push_support;
mod support;

#[path = "server/account_deletion.rs"]
mod account_deletion;
#[path = "server/admin_recovery.rs"]
mod admin_recovery;
#[path = "server/admin_roles.rs"]
mod admin_roles;
#[path = "server/automatic_add.rs"]
mod automatic_add;
#[path = "server/blob_filesystem_store.rs"]
mod blob_filesystem_store;
#[path = "server/blob_restore.rs"]
mod blob_restore;
#[path = "server/blobs.rs"]
mod blobs;
#[path = "server/bootstrap_admin.rs"]
mod bootstrap_admin;
#[path = "server/channels.rs"]
mod channels;
#[path = "server/clock.rs"]
mod clock;
#[path = "server/commit_decision.rs"]
mod commit_decision;
#[path = "server/commit_retention.rs"]
mod commit_retention;
#[path = "server/configuration.rs"]
mod configuration;
#[path = "server/device_pause.rs"]
mod device_pause;
#[path = "server/devices.rs"]
mod devices;
#[path = "server/dm_readd.rs"]
mod dm_readd;
#[path = "server/dms.rs"]
mod dms;
#[path = "server/durable_storage.rs"]
mod durable_storage;
#[path = "server/federation.rs"]
mod federation;
#[path = "server/first_start.rs"]
mod first_start;
#[path = "server/full_queue.rs"]
mod full_queue;
#[path = "server/game_groups.rs"]
mod game_groups;
#[path = "server/graceful_stop.rs"]
mod graceful_stop;
#[path = "server/group_membership.rs"]
mod group_membership;
#[path = "server/groups_migration.rs"]
mod groups_migration;
#[path = "server/identity_key_lookup.rs"]
mod identity_key_lookup;
#[path = "server/inactivity.rs"]
mod inactivity;
#[path = "server/invite_proof.rs"]
mod invite_proof;
#[path = "server/invite_verified_identity.rs"]
mod invite_verified_identity;
#[path = "server/invites.rs"]
mod invites;
#[path = "server/key_packages.rs"]
mod key_packages;
#[path = "server/liveness_membership.rs"]
mod liveness_membership;
#[path = "server/log_filter.rs"]
mod log_filter;
#[path = "server/message_deletion.rs"]
mod message_deletion;
#[path = "server/message_delivery.rs"]
mod message_delivery;
#[path = "server/messaging_stream.rs"]
mod messaging_stream;
#[path = "server/min_app_version.rs"]
mod min_app_version;
#[path = "server/mute_notifications.rs"]
mod mute_notifications;
#[path = "server/named_groups.rs"]
mod named_groups;
#[path = "server/notification_reliability.rs"]
mod notification_reliability;
#[path = "server/notifier_wakes.rs"]
mod notifier_wakes;
#[path = "server/own_access_wake.rs"]
mod own_access_wake;
#[path = "server/pause_wire.rs"]
mod pause_wire;
#[path = "server/peer_device_revocation.rs"]
mod peer_device_revocation;
#[path = "server/pinned_tls.rs"]
mod pinned_tls;
#[path = "server/presence.rs"]
mod presence;
#[path = "server/push_tokens.rs"]
mod push_tokens;
#[path = "server/quiet_devices.rs"]
mod quiet_devices;
#[path = "server/read_state_sync.rs"]
mod read_state_sync;
#[path = "server/readd.rs"]
mod readd;
#[path = "server/reinvite.rs"]
mod reinvite;
#[path = "server/review_admin_invite.rs"]
mod review_admin_invite;
#[path = "server/revoked_leaves.rs"]
mod revoked_leaves;
#[path = "server/roster.rs"]
mod roster;
#[path = "server/running_locally.rs"]
mod running_locally;
#[path = "server/self_rejoin.rs"]
mod self_rejoin;
#[path = "server/server_info.rs"]
mod server_info;
#[path = "server/service_accounts.rs"]
mod service_accounts;
#[path = "server/session_authentication.rs"]
mod session_authentication;
#[path = "server/signup.rs"]
mod signup;
#[path = "server/snapshot.rs"]
mod snapshot;
#[path = "server/test_inputs.rs"]
mod test_inputs;
#[path = "server/tls_rotation.rs"]
mod tls_rotation;
#[path = "server/vyrds_games.rs"]
mod vyrds_games;
#[path = "server/wake_pings.rs"]
mod wake_pings;
