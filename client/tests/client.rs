// Single integration-test binary for the client crate (test-build-speed R3/D2).
// Each former tests/<area>.rs is a module under tests/client/; the shared helper
// crate lives once here as `mod support` (tests/support/), referenced as
// crate::support from the modules. #[path] is needed: a crate-root file resolves
// `mod x` in its own dir, not a subdir. // spec: tags stay on the test fns.

mod support;

#[path = "client/account_deletion.rs"]
mod account_deletion;
#[path = "client/admin_roles.rs"]
mod admin_roles;
#[path = "client/approved_return.rs"]
mod approved_return;
#[path = "client/audio.rs"]
mod audio;
#[path = "client/audio_content.rs"]
mod audio_content;
#[path = "client/audio_pipeline.rs"]
mod audio_pipeline;
#[path = "client/automatic_add.rs"]
mod automatic_add;
#[path = "client/blob_crypto.rs"]
mod blob_crypto;
#[path = "client/card_fetch.rs"]
mod card_fetch;
#[path = "client/cards.rs"]
mod cards;
#[path = "client/channel_games.rs"]
mod channel_games;
#[path = "client/channels.rs"]
mod channels;
#[path = "client/client.rs"]
mod client;
#[path = "client/commit_checks.rs"]
mod commit_checks;
#[path = "client/commit_recovery.rs"]
mod commit_recovery;
#[path = "client/connection.rs"]
mod connection;
#[path = "client/delete_media.rs"]
mod delete_media;
#[path = "client/device_history_sync.rs"]
mod device_history_sync;
#[path = "client/device_names.rs"]
mod device_names;
#[path = "client/devices.rs"]
mod devices;
#[path = "client/dms.rs"]
mod dms;
#[path = "client/engine_membership.rs"]
mod engine_membership;
#[path = "client/engine_order.rs"]
mod engine_order;
#[path = "client/engine_recovery.rs"]
mod engine_recovery;
#[path = "client/engine_rejoin.rs"]
mod engine_rejoin;
#[path = "client/engine_tick.rs"]
mod engine_tick;
#[path = "client/failed_key_lookup.rs"]
mod failed_key_lookup;
#[path = "client/federation.rs"]
mod federation;
#[path = "client/forward_media.rs"]
mod forward_media;
#[path = "client/game_exit.rs"]
mod game_exit;
#[path = "client/game_push.rs"]
mod game_push;
#[path = "client/game_removal_crash.rs"]
mod game_removal_crash;
#[path = "client/game_settings.rs"]
mod game_settings;
#[path = "client/game_switches.rs"]
mod game_switches;
#[path = "client/group_membership.rs"]
mod group_membership;
#[path = "client/group_state.rs"]
mod group_state;
#[path = "client/hidden_game_groups.rs"]
mod hidden_game_groups;
#[path = "client/identity_keys.rs"]
mod identity_keys;
#[path = "client/image_content.rs"]
mod image_content;
#[path = "client/image_pipeline.rs"]
mod image_pipeline;
#[path = "client/images.rs"]
mod images;
#[path = "client/inactivity.rs"]
mod inactivity;
#[path = "client/invite_proof.rs"]
mod invite_proof;
#[path = "client/invite_verified_identity.rs"]
mod invite_verified_identity;
#[path = "client/key_storage.rs"]
mod key_storage;
#[path = "client/local_notifications.rs"]
mod local_notifications;
#[path = "client/local_store.rs"]
mod local_store;
#[path = "client/logout.rs"]
mod logout;
#[path = "client/manual_readd.rs"]
mod manual_readd;
#[path = "client/media_cache.rs"]
mod media_cache;
#[path = "client/mentions.rs"]
mod mentions;
#[path = "client/mentions_content.rs"]
mod mentions_content;
#[path = "client/message_deletion.rs"]
mod message_deletion;
#[path = "client/message_padding.rs"]
mod message_padding;
#[path = "client/messaging.rs"]
mod messaging;
#[path = "client/missing_dm.rs"]
mod missing_dm;
#[path = "client/mls_storage.rs"]
mod mls_storage;
#[path = "client/moderation.rs"]
mod moderation;
#[path = "client/mute_notifications.rs"]
mod mute_notifications;
#[path = "client/named_groups.rs"]
mod named_groups;
#[path = "client/no_games.rs"]
mod no_games;
#[path = "client/operator_agnostic.rs"]
mod operator_agnostic;
#[path = "client/outdated_app.rs"]
mod outdated_app;
#[path = "client/own_devices_sync.rs"]
mod own_devices_sync;
#[path = "client/pause_commits.rs"]
mod pause_commits;
#[path = "client/pet_health.rs"]
mod pet_health;
#[path = "client/pet_sprites.rs"]
mod pet_sprites;
#[path = "client/pet_visible.rs"]
mod pet_visible;
#[path = "client/pipopipette.rs"]
mod pipopipette;
#[path = "client/pipopipette_engine.rs"]
mod pipopipette_engine;
#[path = "client/pipopipette_store.rs"]
mod pipopipette_store;
#[path = "client/presence.rs"]
mod presence;
#[path = "client/quiet_devices.rs"]
mod quiet_devices;
#[path = "client/reactions.rs"]
mod reactions;
#[path = "client/read_state_sync.rs"]
mod read_state_sync;
#[path = "client/referee.rs"]
mod referee;
#[path = "client/reinvite.rs"]
mod reinvite;
#[path = "client/reinvite_dms.rs"]
mod reinvite_dms;
#[path = "client/relay.rs"]
mod relay;
#[path = "client/resume_across_restart.rs"]
mod resume_across_restart;
#[path = "client/returning.rs"]
mod returning;
#[path = "client/rotation_and_key_packages.rs"]
mod rotation_and_key_packages;
#[path = "client/self_rejoin.rs"]
mod self_rejoin;
#[path = "client/service_accounts.rs"]
mod service_accounts;
#[path = "client/size_limits.rs"]
mod size_limits;
#[path = "client/step_purity.rs"]
mod step_purity;
#[path = "client/sticker_library.rs"]
mod sticker_library;
#[path = "client/sticker_pipeline.rs"]
mod sticker_pipeline;
#[path = "client/sticker_sound.rs"]
mod sticker_sound;
#[path = "client/sticker_text.rs"]
mod sticker_text;
#[path = "client/stickers.rs"]
mod stickers;
#[path = "client/tls_key_rotation.rs"]
mod tls_key_rotation;
#[path = "client/unread_rule.rs"]
mod unread_rule;
#[path = "client/unsent_messages.rs"]
mod unsent_messages;
#[path = "client/upload_refusals.rs"]
mod upload_refusals;
#[path = "client/user_id.rs"]
mod user_id;
#[path = "client/video.rs"]
mod video;
#[path = "client/video_content.rs"]
mod video_content;
#[path = "client/video_sticker.rs"]
mod video_sticker;
#[path = "client/vyrds_bodies.rs"]
mod vyrds_bodies;
#[path = "client/vyrds_games.rs"]
mod vyrds_games;
#[path = "client/vyrds_play.rs"]
mod vyrds_play;
#[path = "client/vyrds_profile.rs"]
mod vyrds_profile;
#[path = "client/vyrds_seal.rs"]
mod vyrds_seal;
#[path = "client/vyrds_seats.rs"]
mod vyrds_seats;
#[path = "client/vyrds_sources.rs"]
mod vyrds_sources;
#[path = "client/vyrds_view.rs"]
mod vyrds_view;
#[path = "client/welcome_recovery.rs"]
mod welcome_recovery;
