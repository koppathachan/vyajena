## 1. Floor — a joining device makes "no earlier history" clear

- [x] 1.0 Surface the core's `history_floor` flag (design B5) on the bridge
  `ChatSummary`; regenerate bindings.
- [x] 1.1 On a device that has no local history for a conversation it is a member
  of, show a notice that messages from before it joined are not on it, rather than
  a silently empty chat. Distinct from the re-add "not kept" notice. Reuse the
  chat's existing notice styling.
- [x] 1.2 Widget test on the fake core, tagged
  `// spec: app-ui/a-joining-device-makes-missing-history-clear`: a joining device
  shows the notice; the original device shows full history and no notice.
- [x] 1.3 `cd app && flutter analyze` clean and `cd app && flutter test` green.

## 2. Proto-first — history request + bundle (wire contract)

- [x] 2.1 Add to `proto/vyajena/v1/` a device-targeted `HistoryRequest` (group id +
  requested bound) and `HistoryBundle` (ordered messages: text, metadata, blob
  references — no bytes) carried as a control/application kind the server queues to
  a single device. Update the wire-transport spec text.
- [x] 2.2 Add `protocol/` bounds: recent-window size (messages per conversation)
  and max bundle/chunk size. Tests in `protocol/tests/`.
- [x] 2.3 `cargo run -p pbgen` and commit the regenerated `pb.rs` files. `buf lint`
  and `buf breaking --against '.git#branch=main'` clean.

## 3. Core — source side (send a bundle)

- [x] 3.1 On an online device of user U, answer a `HistoryRequest` for a group it
  holds by selecting the bounded window, serializing text + blob references,
  encrypting to the requesting device, and sending the device-targeted bundle
  (chunked under the `protocol/` cap). Never include blob bytes.
- [x] 3.2 End-to-end test in `client/tests/`, tagged
  `// spec: device-history-sync/online-source-serves-a-bounded-bundle`: a second
  device receives the source's recent history; the server stores ciphertext only.

## 4. Core — joiner side (request, receive, merge)

- [x] 4.1 On join (fresh link or re-add) with no local history for a group, emit a
  `HistoryRequest` carrying the user-chosen bound. Re-add uses the same trigger.
  (The user-chosen bound is the default recent window for now; the link-time
  choice is Task 5.1, still owner-gated and app-side.)
- [x] 4.2 Receive a `HistoryBundle`, decrypt, de-duplicate against live messages,
  and merge by `server_seq`. Idempotent across re-delivery and chunks.
- [x] 4.3 When no source is online, complete the join and leave the floor notice;
  retry the request when a same-user device next connects. Never block the join.
  (Core floor flag + retry landed; the Dart floor *notice* is Task 1's UI.)
- [x] 4.4 End-to-end tests in `client/tests/`, tagged
  `// spec: device-history-sync/a-joining-device-requests-and-merges-history` and
  `// spec: device-history-sync/backfill-never-blocks-the-join`.
- [x] 4.5 App — live-redraw on backfill: a backfill merge inserts earlier
  messages and emits `ChatsChanged` (not `Message`), so `ChatModel` re-reads
  the history on that event. An already-open conversation refreshes live
  instead of staying on "No messages yet" until a restart. Widget test tagged
  `// spec: app-ui/a-joining-device-makes-missing-history-clear`.

## 5. App — unavailable media

- [x] 5.1 ~~At link time, ask the user to copy full or recent-only history.~~
  Dropped by the owner (2026-12-17, design B6): always full, no link-time screen.
- [x] 5.2 Render a transferred blob reference whose blob has expired/been purged as
  a clear "media unavailable" placeholder, distinct from a loading blob.
- [x] 5.3 Widget test tagged `// spec: app-ui/unavailable-media-placeholder`.
  `flutter analyze` + `flutter test` green.

## 7. Core — full history, read mark, games (design B6–B8)

- [x] 7.1 Full history: the joiner requests `recent_limit = 0`; the source pages
  through the whole chat (no `MAX_RECENT_WINDOW` cap for a full request), chunked
  under `MAX_CHUNK_BYTES`. Test tagged
  `// spec: device-history-sync/online-source-serves-a-bounded-bundle` (scenario:
  long history is sent in chunks, not truncated).
- [x] 7.2 Proto-first: `HistoryPayload.read_up_to_seq` (additive). `cargo run -p
  pbgen`; `buf lint` + `buf breaking` clean. Source fills it from its read mark;
  joiner advances its mark monotonically to its newest merged row at or below it.
  Test tagged
  `// spec: device-history-sync/backfilled-history-arrives-as-read-as-it-was-on-the-source`.
- [x] 7.3 Merge applies backfilled `GameEvent`s to the game log
  (`record_game_event`), like the live path. Test tagged
  `// spec: device-history-sync/backfilled-game-events-join-the-game-log`: a game
  started before the joiner linked is joinable from it.

## 8. Core — channel posts (design B9)

- [x] 8.1 Proto-first: `HistoryMessage.channel_id` and
  `HistoryPayload.channel_reads` (`ChannelReadMark`), additive. `cargo run -p
  pbgen`; `buf lint` + `buf breaking` clean.
- [x] 8.2 Routing rule `protocol::device_history_sync::history_target`. Fast
  tests in `protocol/tests/protocol/device_history_sync.rs` tagged
  `// spec: device-history-sync/channel-posts-travel-in-the-channels-group-backfill`.
- [x] 8.3 Joining the channels group emits `RequestHistory`. Fast step test
  `joining_the_channels_group_requests_its_history_and_is_no_admin_event`
  (`client/tests/client/engine_membership.rs`).
- [x] 8.4 Source walks the group chat and every channel chat, tags posts and
  sends channel read marks. The joiner files them by channel via
  `ensure_channel` and advances each channel's mark. E2e
  `a_linked_device_backfills_channel_posts_under_their_channels`
  (`client/tests/client/device_history_sync.rs`), same tag.

## 6. Done

- [x] 6.1 `openspec validate device-history-sync --strict`, `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt
  --check` all green.
