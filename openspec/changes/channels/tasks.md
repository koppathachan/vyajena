## 1. Proto and protocol

- [ ] 1.1 `admin.proto` `CreateChannelsGroup`; `messaging.proto` `Envelope.channel_id`, `MutePrefs.subscribed_channel_ids`; `prefs.proto` `SetChannelSubscription`; `content.proto` `Content.channel_id`, `ChannelDirectory`; `cargo run -p pbgen`; `buf lint`
- [ ] 1.2 `protocol/`: `CHANNELS_EXTENSION_TYPE` (0xF0A5), `GroupKind::Channels`, commit authority as the lobby, `channels` module (id length, `MAX_CHANNELS`, name rule), `PROTOCOL_VERSION` 5; tests

## 2. Server

- [ ] 2.1 Migration: group kind `channels`, `key_packages.channels_capable`, `envelopes.channel_id`, `channel_subscriptions`
- [ ] 2.2 `Admin.CreateChannelsGroup` and `CloseGroup` refusal; tests `channels/the-channels-group`
- [ ] 2.3 Join notices and capable KeyPackages; tests `channels/everyone-is-in-the-channels-group`, `channels/channels-reach-only-version-5-apps`, `channels/commit-authority-in-the-channels-group`
- [ ] 2.4 Envelope checks and push gate; tests `channels/channel-posts-carry-the-channel-id`, `channels/only-subscribers-are-woken`
- [ ] 2.5 `Prefs.SetChannelSubscription` and the snapshot; tests `channels/join-and-leave-a-channel`

## 3. Client core

- [ ] 3.1 Store migration (`channels`, `channels_group`), KeyPackage capability and one-time re-upload
- [ ] 3.2 Channels group lifecycle: create (admin), join from Welcome, add on `JoinNotice`, directory re-send after adds
- [ ] 3.3 Directory, create and archive; posts routed by encrypted id; outbox tags
- [ ] 3.4 Subscriptions (join, leave, posting joins, snapshot sync); `chats()` and `channels()`
- [ ] 3.5 End-to-end tests for every `channels/*` client requirement

## 4. Bridge and app

- [ ] 4.1 Bridge API (`channels`, `create_channel`, `archive_channel`, `join_channel`, `leave_channel`, chat kind channel); `flutter_rust_bridge_codegen generate`
- [ ] 4.2 App: Channels list, channel screen (Join button, no games), `#lobby` naming, row Leave/Archive, admin create; widget tests

## 5. Checks

- [ ] 5.1 `cargo fmt --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, `buf lint`, `flutter analyze`, `flutter test`, `openspec validate channels --strict`
- [ ] 5.2 Update `openspec/config.yaml` and `docs/architecture-decisions.md` with the owner-approved channel tag metadata
