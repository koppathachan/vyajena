## Why

A combined local test of main on phones (2026-12-20) ran devices upgraded from
older apps. Besides the stale KeyPackages fixed in `referee-game-push` (design
note "Stale KeyPackages", task 12.1), it found:

- **Blobs are never padded.** In a DM where both users run the new app, no leaf
  lists `0xF0A7`, so every blob goes out unpadded. The core decides at upkeep
  that a leaf without the current markers is due for rotation, but the rotate
  job then re-checks only the weekly age and drops the commit. No leaf ever
  re-lists its capabilities after an upgrade, so existing groups also never
  open the game push gate (`0xF0A8`).
- **The chat list's `+` button and Channels row are missing after a cold
  start** until something reloads the list: it reads the server's features
  before the first connect and is not told when they become known.

## What Changes

- **The rotate job honours the upgrade.** The rotate job and the upkeep use one
  rule: a leaf is due when it is a week old or lacks the core's current
  markers. Existing groups then re-list `0xF0A7` and `0xF0A8` after an upgrade,
  as `message-padding` already requires.
- **The chat list reloads on connect.** It re-reads the server's features when
  the core reports the connection is up.

## Capabilities

### Modified Capabilities

- `app-ui`: Create affordance says the list re-reads the server's features on
  connect (new scenario).

No requirement change for blob padding: the code did not meet
`message-padding: The own leaf lists the core's current capabilities`, and now
does.

## Impact

- **client/:** rotation rule (`keys::own_leaf_due`), rotate job.
- **app/:** chat list reload on connect.
- **Rollout:** client only; no proto or server change.
