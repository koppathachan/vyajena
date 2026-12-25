# Tasks: pet-reactions

## 1. Proto and art
- [x] 1.1 `Content.reaction` (21), `Reaction`, `ReactionPose` in `content.proto`; `buf lint`,
  `buf breaking`, `cargo run -p pbgen`.
- [x] 1.2 The `love` frame for each species in `tools/pet-art`, rebuilt assets, `check.py`;
  `ReactionPose` and its art in `client/src/pet`. Test
  `// spec: pet-reactions/reaction-art-comes-from-the-core`.

## 2. Core
- [x] 2.1 Encode and decode, with the empty-directory body, silent and padded. Fast tests
  `// spec: message-content/inner-content-format`, `// spec: pet-reactions/older-apps-show-nothing`,
  `// spec: pet-reactions/reactions-stay-end-to-end-encrypted`.
- [x] 2.2 Store: the `reactions` table, the migration that reads stored rows, which reaction
  counts, deletes, chat removal. Fast tests `// spec: pet-reactions/one-reaction-per-person`,
  `// spec: pet-reactions/order-and-deletion`.
- [x] 2.3 Client: `react`, its refusals, reactions on `Message`, the change event, blocked
  users. Tests `// spec: pet-reactions/react-with-a-pet-pose`,
  `// spec: pet-reactions/reactions-are-quiet`,
  `// spec: pet-reactions/blocked-users-reactions-are-hidden`.
- [x] 2.4 Outbox: no clear `channel_id`; history backfill. Test
  `// spec: pet-reactions/reactions-reach-a-new-device`.
- [x] 2.5 One full-path test against a server: react, change and remove across devices, in a
  DM and in a channel.

## 3. Bridge and app
- [x] 3.1 Bridge: `react`, reaction art, reactions on messages; regenerate the bindings.
- [x] 3.2 Poses in the long-press sheet, pets under the message, the who-reacted list. Widget
  tests in every theme `// spec: pet-reactions/picking-and-showing-reactions`,
  `// spec: pet-reactions/the-reactor-s-own-pet`.

## 4. Checks
- [x] 4.1 `cargo fmt`, clippy, workspace tests, `flutter analyze`, `flutter test`, `buf lint`,
  `openspec validate --strict`.
- [x] 4.2 Look at it on a simulator with a temporary server, in the normal and Bouncy Balls
  themes.
