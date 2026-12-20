## Why

The owner's requirement: "when i deploy it all devices/users must be using
referee". The combined local test of main 6205da6a (2026-12-20) showed it does
not happen today:

- A DM game ran in the DM itself, with no referee and no game pushes. Games
  move to a chat's hidden game group only once every leaf of the chat lists
  `0xF0A9`, and an upgraded device re-lists its lobby leaf only after a random
  delay of up to an hour (`ROTATION_MAX_JITTER`).
- The lobby holds two long-inactive devices whose leaves will never re-list, so
  its gate would stay closed for good. The same per-leaf rule keeps game pushes
  (`0xF0A8`) and blob padding (`0xF0A7`) off wherever one old leaf remains.
- `ServerInfo.min_app_version` is advisory only. The server never refuses an
  old app; an app that skips or fails the check still connects.

## What Changes

- **The server enforces the minimum app version.** Every app request states
  the app's version in its `user-agent` (`vyajena-app/<version>`). With
  `[app] min_version` set, the server refuses a request with no version or a
  lower one, with `FAILED_PRECONDITION` and the minimum in
  `x-vyajena-min-app-version`, on every RPC and stream open (resumes included),
  except `GetServerInfo`, `GetChallenge`, `RegisterService` and the federation
  link. Service devices (the referee) are exempt. The core reports the refusal
  and the app shows its blocking update screen, also mid-session.
- **The forced upgrade replaces the per-leaf gates.** The hidden game group
  (`0xF0A9`), game push (`0xF0A8`) and blob padding (`0xF0A7`) gates are
  dropped; devices still list the markers. Raising `min_version` to the
  release that ships this change is a deploy step.
- **No fallback.** Every game event of a chat goes through its hidden game
  group. A game start waits, shown as "Setting up game…", until the group
  exists and holds the referee; after a bounded wait it fails with "Couldn't
  set up the game", which the user can retry. A game started in the chat
  itself before hidden game groups ends void ("Cancelled"), and a game event
  received in a chat itself is dropped.
- **Re-announce on upgrade.** A device whose own leaf lacks its current
  markers updates it at once in every group, lobby included, with no jitter.
  The weekly rotation keeps its jitter.
- **Admin pane:** up to four action tiles per row across the tab's width.

## Capabilities

### Modified Capabilities

- `wire-transport`: Protocol version negotiation (the minimum is enforced, no
  longer advisory); new requirement Minimum app version is enforced.
- `app-ui`: Update nudge (a server refusal shows the blocking screen).
- `app-shell`: Contacts tab (admin tiles, up to four per row).
- `group-membership`: Own leaf rotation (capability change: no jitter).
- `game-push`: Game push needs every member's capability (no leaf gate).
- `message-padding`: Blob padding waits for every member's app (no leaf
  gate); The own leaf lists the core's current capabilities (no jitter).
- `hidden-game-groups`: Hidden game groups need every member's app (the
  enforced minimum, not the leaves); Games in a chat are played in its hidden
  game group (no fallback, the referee, the bounded wait).
- `la-pipopipette`: Starting a game (old in-chat games end void).
- `no-games`: An opted-out device declines invites (the old-app scenario becomes
  an invite sent before the inviter's device saw the setting).

## Impact

- **protocol/:** app version parse and compare, metadata names.
- **server/:** auth layer and `Authenticate` check the version; startup warns
  when `min_version` is unset.
- **client/:** sends the app version; `UpdateRequired`; gates dropped; game
  routing, setup timeout, legacy games void; lobby re-announce.
- **bridge/ and app/:** app version passed in; update-required event; game
  setup state and retry; admin tile grid.
- **Rollout:** server and app together. Deploy the server with
  `[app] min_version` set to the app release that ships this change, after
  that release is in the stores. Until a user updates, their app shows the
  update screen. No proto change.
