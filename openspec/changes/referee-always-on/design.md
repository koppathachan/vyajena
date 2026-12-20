## Context

Change `service-class-referee` (#205) moved games into one hidden game group per
chat, gated on `0xF0A9` in every leaf of the chat. The owner's combined local
test of 6205da6a ran a DM game in the DM itself: no hidden game group, no
referee, no pushes. The gate was still closed, because an upgraded device
re-lists its leaf through the upkeep rotation, and in the lobby that waits a
random delay of up to `ROTATION_MAX_JITTER` (1 h). The lobby also holds two
long-inactive devices whose leaves never re-list, so its gate would never open.

The owner's requirement: every device and user is on the referee at deploy,
through a forced upgrade, with no fallback. Plan approved 2026-12-20.

## Goals / Non-Goals

**Goals:** a device below the minimum cannot use the server at all; no
capability gate can be held closed by a device that cannot log in; a game never
runs in a plain chat; an upgraded device announces its capabilities at once;
the admin tiles fit in two rows.

**Non-Goals:** the older markers' gates (`0xF0A2`–`0xF0A6`: DMs, named groups,
the game marker, channels, admin sets). They concern features every supported
app has had for months and are out of scope; a later change can fold them into
the same rule.

## Decisions

### D1: The server enforces `min_version` (wire-transport: Minimum app version is enforced)

The plan assumed the server refused old apps at login. It does not:
`ServerInfo.min_app_version` was advisory, and the app checked it itself before
connecting (fail-open on any error). A forced upgrade needs the server to
refuse.

- **How the app states its version:** in the `user-agent` request header, as
  the product token `vyajena-app/<version>`, set once on the channel
  (`Endpoint::user_agent`), so every unary call and every stream carries it with
  no per-call code. `user-agent` is the standard place for the client software
  and its version (RFC 9110 §10.1.5). The Dart shell passes its store version
  (pubspec `version`, the same value the update nudge compares) into the core.
- **What is refused:** with `[app] min_version` set, a request whose
  `user-agent` has no `vyajena-app/` token, an unparseable version, or a lower
  version, gets `FAILED_PRECONDITION` with `x-vyajena-min-app-version: <min>`.
  Old apps send no token, so they are refused.
- **Where:** in the auth layer, before every RPC, the `Connect` stream open
  included, which is also how a stream resumes after a reconnect (the server
  restarts at deploy, so every stream reopens). `Register` is checked before
  its handler. `Authenticate` is checked in its handler, where the device and
  its class are known.
- **Exempt:** `GetServerInfo` (the app must learn the minimum to show the
  screen), `GetChallenge` (returns only a nonce), `RegisterService` and service
  devices (the referee daemon is no app and has no app version), and the
  federation link (server to server).
- **Comparison:** `major.minor.patch` integers, build metadata after `+`
  ignored, the same rule as the app's update nudge. The server is fail-closed
  (a missing or bad version is refused); the app stays fail-open about the
  advisory, and the server's refusal now catches what the app lets through.
- **The app:** the core turns the refusal into `UpdateRequired` (an error on
  signup or linking, an event on connect); the app then shows its blocking
  update screen and stops the core, also when the refusal comes mid-session
  after a deploy.
- **Unset minimum:** nothing is enforced, as before. The server logs a warning
  at startup, because D2 relies on the minimum.

Other clients of the core (the `tui`, the dev `bot`) send no app version and
are refused by a server with a minimum, like an old app. Acceptable: they are
development tools; a later change can give them a version if needed.

### D2: The forced upgrade replaces the per-leaf gates

The gates existed so that one old app in a group would not receive what it
cannot handle: a hidden game group it would list as a chat (`0xF0A9`), a
referee hello or sealed registration it would show as a placeholder (`0xF0A8`),
a padded blob it would not strip (`0xF0A7`). Once the server refuses every app
below the minimum, no such app receives anything: it cannot connect, and when
it updates, it processes its backlog as the new app. A leaf proves only what
the app could do when it last committed, not what it can do now, so a stale
leaf of an updated device, or the leaf of a device that will never connect
again, held the gate closed for nothing.

- **`0xF0A9`, hidden game groups:** dropped. A device creates and adds to a
  chat's hidden game group whatever the chat's leaves list.
- **`0xF0A8`, game push:** dropped, for the same reason. The game push gate
  was read in the game group, whose leaves come from KeyPackages; a device that
  never uploads again (long inactive) keeps stale one-time KeyPackages, so one
  such device could close the gate of every new game group it is added to.
- **`0xF0A7`, blob padding:** dropped. A padded blob is only read by an app
  that can connect, which strips it.

Devices keep listing all three markers in every KeyPackage and leaf: the server
and other clients may still read them, and the rotation rule (D4) uses them to
know a leaf is current.

The risk moves to the deploy: the server must run with `min_version` at least
the app release that ships this change. If the operator leaves it unset, old
apps can connect and meet hidden game groups, referee messages and padded
blobs. That is the startup warning in D1 and the rollout step in the proposal.

A device that cannot log in blocks nothing:

- No gate reads its leaf.
- A game start waits for desired users only up to `START_WAIT` (30 s); an Add
  that cannot land (an old KeyPackage lacking a required extension) leaves that
  user out and is retried later.
- The server's inactivity removal takes it out of every group after
  `INACTIVITY_TIMEOUT`.

### D3: No fallback (hidden-game-groups: Games in a chat are played in its hidden game group)

- **Every own game event of a chat** goes through its hidden game group.
  `step::hidden::route` no longer returns `InChat` for a chat that can have one.
- **The start waits** until the group is linked, holds the referee the server
  offers, and holds every desired user (that last part waived after
  `START_WAIT`). The offered referee is never waived: a game without it is the
  fallback the owner ruled out. A server that offers no referee (no `[game]
  referee` in its config) still plays every game in the hidden game group,
  just unrefereed: that is the operator's choice, not a fallback, and it keeps
  servers without a game server (and the end-to-end tests) working. The app
  shows "Setting up game…" meanwhile.
- **Deferred to a follow-up PR (owner-approved).** A server
  that offers no referee hides games entirely: the core refuses game calls and
  the app shows no game UI. It is left out of this change because nearly every
  end-to-end game test runs on a server with no referee; the follow-up adds a
  test referee to the harness first.
- **Bounded wait:** after `GAME_SETUP_TIMEOUT` (2 min) of connected time, own
  game events still waiting for the group fail, and the app shows "Couldn't set
  up the game. Tap to retry." Retry re-queues them with a fresh deadline. The
  wait is counted from the later of the event's creation and the current
  connection, so an event queued offline is not failed at reconnect.
- **Old in-chat games:** a game that started in the chat itself before hidden
  game groups is folded as void ("Cancelled"). Its players are not in a
  refereed game and their next move would have gone through the chat again.
  Voiding records no winner and no loser, the same outcome as a removal from a
  game group.
- **Received in a chat:** a game event received in a chat that can have a
  hidden game group (not in a game group) is dropped, so a modified client
  cannot run a game there either. Before this change such events came only
  from old apps, which can no longer connect.
- **Backfilled games:** device history sync carries a chat's game events with
  the chat. A game backfilled into a chat that has a hidden game group is
  recorded as one of its hidden games, so it is played on there and not
  mistaken for an old in-chat game.
- **no-games scenario:** "Old app invites Bob in a DM" described an older app
  starting a game in the DM itself; that can no longer happen. The requirement
  stands for an invite sent before the inviter's device saw Bob's setting; the
  fast tests of `games::opt_out::declines` cover it, and the end-to-end test of
  the old-app path is removed.

### D4: Re-announce on a capability change (group-membership: Own leaf rotation)

DMs and named groups already rotated a non-current leaf with no delay; the
lobby used the jitter for both cases. Now a leaf that lacks the core's current
markers is updated at once in every group, the lobby included. The weekly
rotation of a current leaf keeps the jitter.

The jitter is not there for privacy: every member sees the update commit
anyway, and its timing reveals no more with or without the delay. It is there
to spread load and avoid `STALE_EPOCH` races when many devices fall due at the
same moment, which happens on the weekly schedule (devices that joined
together age together) and not on an upgrade (devices install the update at
different times). A lost race is retried after catching up either way.

### D5: Admin tiles (app-shell: Contacts tab)

The admin's actions were a 248 pt square, two tiles per row, so five tiles
took three rows. They now fill the tab's width, up to four per row, each at
most 96 pt wide, so eight tiles take two rows on a 375 pt iPhone 12 mini
(375 − 32 padding − 3 × 12 gaps = 307 pt, four tiles of about 77 pt).

## Risks / Trade-offs

- [Operator forgets `min_version`] → old apps meet hidden game groups and
  padded blobs. Mitigation: startup warning; the deploy checklist.
- [An app's version string is unusual, e.g. `1.15.0-beta`] → the server refuses
  it. Release builds use the pubspec `x.y.z+n` form.
- [The referee is offered but unreachable] → every start fails after
  `GAME_SETUP_TIMEOUT` with a retry. Intended: games are refereed or not
  played.
