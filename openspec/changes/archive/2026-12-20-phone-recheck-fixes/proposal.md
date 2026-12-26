## Why

The owner's phone re-check of `referee-always-on` on a local stack found a muted
DM still getting game pushes (E), an old app that is already open showing the
update screen only after a relaunch (F), and the chat list still showing the
closed DM with the old invite-registered referee user after the admin removed
that user (G). It also noted that `referee-always-on` did not bump the app
version (H). The re-check of these fixes then found the iPhone never registered
for game pushes (I).

## What Changes

- **E (bug):** a hidden game group has no mute of its own. A device's game push
  registration there carries the mute of the chat the group belongs to (DM,
  named group or lobby), and the device that sets a mute re-registers at once,
  not only its other devices.
- **F (bug):** the blocking "Please update" screen covers every open screen,
  a chat or a game included, not just the home. The core also reports "update
  required" when the stream or any request of the running engine is refused,
  not only on connect and token renewal.
- **G (migration leftover, no code):** the spec keeps a DM with a removed user
  as a closed, greyed row that the user can swipe away (direct-messages: DM
  closed on user removal; message-deletion: Remove a closed DM). The referee
  migration notes in the owner's runbook now say so.
- **I (bug):** a game push registration that the outbox fails (it was queued
  just before the device learned its user had turned games off) counts as not
  sent, so it goes out again when it is next due, such as when games are back on.
- **H (release process, no change):** the app version is raised by a separate
  release PR, not by feature PRs.

## Capabilities

### New Capabilities

### Modified Capabilities

- `game-push`: Devices register sealed to the referee (a hidden game group's
  mute is its chat's).
- `app-ui`: Update nudge (the blocking screen covers every screen).
- `wire-transport`: Minimum app version is enforced (the core reports a refusal
  of any request the running engine sends).

## Impact

- **client/:** `Store::is_chat_muted`; game push sync uses it; the mute job
  marks game push dirty; the engine re-checks registrations after a job and
  treats an update-required stream end or step error like a refused connect.
- **app/:** `MustUpdateCover` wraps the navigator; `UpdateGate` keeps only the
  banner.
- **the owner's runbook:** the referee migration's closed DM note.
- **Rollout:** ships with the next app release; no server or wire change.
