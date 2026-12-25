# Tasks: channel-sharing

## 1. Wire contract
- [x] 1.1 Add the channel target to `Mention` in `content.proto`; run `cargo run -p pbgen`;
  `buf lint` and `buf breaking` pass.

## 2. Device core
- [x] 2.1 Encode and decode a channel mention; drop an id that is not 16 bytes. Fast tests
  `// spec: message-content/mentions`.
- [x] 2.2 A channel mention never counts as mentioning a user. Same test id.
- [x] 2.3 Creating a channel queues the lobby announcement in the same transaction. Test
  `// spec: channels/a-new-channel-is-announced-in-lobby` against a real server: Bob gets one
  message and one wake push; a refused create posts nothing.

## 3. Bridge
- [x] 3.1 The channel target in the bridge's mention type; regenerate the bindings.

## 4. App
- [x] 4.1 The `#` picker in every composer and caption field. Widget tests.
- [x] 4.2 People outside the chat in the `@` picker, marked. Widget tests.
- [x] 4.3 Tappable names: channel, person, unknown channel, archived channel. Widget tests.
- [x] 4.4 Share on a channel and on a member's profile. Widget tests.

## 5. Checks
- [ ] 5.1 Workspace tests, clippy, fmt, `flutter analyze`, `flutter test` and
  `openspec validate channel-sharing --strict` pass.
- [ ] 5.2 On an iPhone and an Android phone: create a channel, get the alert, tap the name,
  join; share a channel and a person into a DM.
