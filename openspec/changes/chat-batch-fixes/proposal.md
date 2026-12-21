## Why

The owner's reports of 2026-12-21, found while preparing the 0.13.2 / 1.15.1
release:

- The profile-backfill test of #216 timed out in 8 of 12 local runs. The cause is
  not the backfill: `Client::set_profile` stored the user's own name only once the
  server accepted it, so a pet or sharing change made before then sent a
  `Profile` without the name, and that later profile won on every other device.
  Members could lose a user's display name.
- Sending a message pauses the user's music (YouTube Music): the send and receive
  blips take the audio session.
- On a Chats row, the pet marker sits before the time. The owner wants it at the
  row's end, the time before it.
- A closed ("deactivated") named group cannot be removed from the chat list; only
  a closed DM can.

## What Changes

- **Core:** `set_profile` stores the own row before sending, like every other
  profile setter. An accepted own `Profile` no longer overwrites a stored row that
  is newer than it.
- **App:** the arcade blips play mixed with other audio: they request no audio
  focus on Android and play in the iOS ambient category, unless a video or a
  recording holds the session.
- **App:** a Chats row ends with the pet marker; the time and badges come before it.
  Contacts rows already end with the pet.
- **Server + core + app:** a closed named group can be removed like a closed DM.
  `Dms.RemoveClosedDm` accepts a closed named group, and its removal syncs to the
  user's other devices through the same removed set. No `.proto` message changes;
  only the RPC's comment.

## Capabilities

### New Capabilities
None.

### Modified Capabilities
- `message-content`: new requirement "Own profile changes build on each other".
- `message-deletion`: new requirement "Remove a closed group"; "Removed-conversation
  sync" accepts a closed named group.
- `app-ui`: new requirement "In-app sounds mix with other audio".
- `app-shell`: new requirement "A Chats row ends with the pet".

## Impact

Core (`client.rs`, `engine/outbox.rs`, `engine/jobs.rs`, `store/dms.rs`), bridge
(`remove_closed_chat`), server (`dms/mod.rs`), app (`send_sound.dart`,
`video_audio.dart`, `voice_plugins.dart`, `chat_list_screen.dart`). A new app
against an old server gets `PERMISSION_DENIED` when removing a closed group, shown
as an error; nothing is deleted. No migration.
