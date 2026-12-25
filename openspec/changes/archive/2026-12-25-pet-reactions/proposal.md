## Why

People want to answer a message without writing one. The owner wants reactions, with the
pet in place of standard emoji: "its reactions. but we use the pet as emojis"
(2026-12-25).

## What Changes

- **Pet poses.** Long-press a message and pick one of seven poses of your own pet: Love,
  Yay, Haha, Aww, Hmm, Argh, Zzz. Six use art the pets already have; Love is new.
- **On the message.** Each reactor's own pet sits under the message in the chosen pose.
  Tapping the pets shows who reacted and how.
- **One each.** A person has one reaction per message. Another pose replaces it, the same
  pose removes it.
- **Everywhere.** DMs, groups, channels and the lobby; on text, pictures, stickers, cards,
  voice and video. Not on game cards, deleted messages or unsent messages.
- **Quiet.** No push, no unread count, no sound, and no feeding of the pet.
- **Older apps** show nothing for a reaction, and show the ones they received once they
  are updated.

Touches `proto/vyajena/v1/content.proto` (one new field and message inside the encrypted
content). No server, relay or notifier change, so no server deploy.

## Decisions by the owner (2026-12-25)

- A reaction shows the reactor's own pet, not one shared set.
- The set is the six existing poses plus a new Love pose.

No open decision is left.

## Capabilities

### New Capabilities
- `pet-reactions`: sending, storing and showing reactions, their poses and their privacy.

### Modified Capabilities
- `message-content`: the encrypted content may carry a reaction beside its body.

## Impact

`content.proto` and generated code; the device core (content, store with a migration,
history backfill, client API); pet art and its build script; the bridge; the chat screens.
