# Tasks: channels-tab-and-cards

## 1. Contract
- [x] 1.1 `Image.card` (`Card { link, note }`) in `content.proto`; `buf lint`,
  `buf breaking`, `cargo run -p pbgen`.
- [x] 1.2 `protocol::cards`: limits, link rule, refused addresses, tilt from a message id;
  fast tests.

## 2. Core
- [ ] 2.1 Spike: HTTPS fetch with bundled roots on a real iPhone and Android phone; record the
  binary size change and result under D3.
- [x] 2.2 Fetcher with every bound; tests against a local HTTPS server.
- [x] 2.3 Title and picture from page tags; fast tests on saved small samples.
- [x] 2.4 Send, store, receive, forward and delete a card; drop invalid parts on receipt; an
  end-to-end test that the reader contacts no other host.
- [x] 2.5 Plain picture when there is none.
- [x] 2.6 Seen channels (migration) and the new-channel dot.
- [x] 2.7 Bridge API and generated bindings.

## 3. App
- [x] 3.1 Channels tab, Join button, dot; remove the Chats button.
- [x] 3.2 Polaroid: flip, link button, tilt, reduced motion, screen reader, both themes;
  bundle Caveat with its license.
- [x] 3.3 New card screen with defaults, changes and the notice about the site.
- [x] 3.4 Channels in the share picker; a shared link opens New card.
- [x] 3.5 Reply quote and chat preview for a card (the app has no message search).
- [x] 3.6 A default text on the back of a card without a note.
- [x] 3.7 New card starts with the link and is edited on a large card that turns over (D8);
  the card's link from the core with the defaults.

## 4. Docs
- [x] 4.1 `openspec/config.yaml` and `docs/architecture-decisions.md`: the fetch exception.
- [x] 4.2 The privacy policy in this repo's two files; tell the tracker the published page
  must change with the release.

## 5. Done
- [x] 5.1 Workspace tests, clippy, fmt, `buf lint`, `flutter analyze`, `flutter test` and
  `openspec validate channels-tab-and-cards --strict` pass.
- [ ] 5.2 Checked on an iPhone and an Android phone: a song card made, flipped and opened.
