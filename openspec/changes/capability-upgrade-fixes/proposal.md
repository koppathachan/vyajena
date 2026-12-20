## Why

A combined local test of main on phones (2026-12-20) found that devices upgraded
to an app with the padding marker `0xF0A7` and the game push marker `0xF0A8`
still look old to their groups:

- **Game push never starts in a new game group.** The server hands out a
  device's oldest one-time KeyPackage first. Every upgraded device still holds
  dozens from older apps, which lack `0xF0A8`, and the server cannot filter on
  that marker. A new game group therefore gets old leaves, the gate stays
  closed, and the app says "Game notifications need everyone on the latest
  app".
- **Blobs are never padded.** In a DM where both users run the new app, no leaf
  lists `0xF0A7`, so every blob goes out unpadded. The core decides at upkeep
  that a leaf without the current markers is due for rotation, but the rotate
  job then re-checks only the weekly age and drops the commit. No leaf ever
  re-lists its capabilities after an upgrade.
- **The chat list's `+` button and Channels row are missing after a cold
  start** until something reloads the list: it reads the server's features
  before the first connect and is not told when they become known.

## What Changes

- **Upload can replace.** `UploadKeyPackagesRequest` gains
  `replace_one_time`: when set, the server deletes the device's stored one-time
  KeyPackages in the same transaction before storing the new ones.
- **Newest first.** The server hands out a device's newest matching one-time
  KeyPackage first, so a fresh upload is used before anything left over.
- **One replacing upload per upgrade.** A core whose current markers have not
  yet been uploaded sends a fresh set with `replace_one_time`. The flag that
  records it gets a new name, so every device on main replaces its old set once.
  The last-resort KeyPackage is already replaced on every upload.
- **The rotate job honours the upgrade.** The rotate job and the upkeep use one
  rule: a leaf is due when it is a week old or lacks the core's current
  markers. Existing groups then re-list `0xF0A7` and `0xF0A8` after an upgrade,
  as `message-padding` already requires.
- **The chat list reloads on connect.** It re-reads the server's features when
  the core reports the connection is up.

## Capabilities

### Modified Capabilities

- `key-directory`: KeyPackage upload (replace), KeyPackage fetch (newest
  first), and a new requirement that an upgraded core replaces its KeyPackages.

No requirement changes for blob padding or the chat list: the code did not meet
`message-padding: The own leaf lists the core's current capabilities` and
`app-ui: Create affordance`, and now does.

## Impact

- **proto/:** `keys.proto` field `replace_one_time = 3`; regenerated `pb.rs`.
- **server/:** `keys` upload and fetch.
- **client/:** upload job, rotation rule, renamed KeyPackage flag.
- **app/:** chat list reload on connect.
- **Rollout:** additive. An old server ignores the field (old KeyPackages stay,
  oldest first, as today). An old client never sets it. Deploy the server
  before relying on game push in new groups.
