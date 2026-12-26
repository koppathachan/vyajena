## Context

Evidence is the owner's combined local test on `referee-always-on` (main
323bb09b): the DM was muted, yet a `your_turn` game push went out and the
referee's `push_mutes` held `muted = 0`; an old 1.14.0 app open on a game
screen showed nothing until relaunched; bob's chat list still showed the closed
DM with the old `referee` user.

## Goals / Non-Goals

**Goals:** fix E and F; settle G and H from the spec and the release process.

**Non-Goals:** a server log line for a refused old app (the test noted none);
hiding closed DMs.

## Decisions

### D1: A hidden game group answers with its chat's mute (E)

The user mutes the chat; the mute set holds the chat's group id. Game push sync
read the hidden game group's own id, which is never muted, so every
registration said `muted = false`. `Store::is_chat_muted` maps a linked hidden
game group to its parent (DM, named group, lobby) and any other group to
itself (an old visible game group keeps its own mute). The spec's "that group"
in Devices register sealed to the referee is ambiguous since hidden game groups;
the delta says which group.

Every other per-chat read for game groups was checked: unread counts and games
waiting are stored and counted under the parent chat (`via_game_group`),
the notification summary filters game-overs by the parent chat's row, and the
every-move/my-turn setting is per user, not per chat. No other read used the
hidden group's id.

A second cause was found while testing: the device that sets a mute wrote it
locally but never marked game push dirty. Only the user's other devices, which
adopt the `MutePrefs` snapshot, re-registered. The mute job now marks it, and
the engine re-checks registrations after any job.

### D2: The blocking screen sits above the navigator (F)

The core already emitted `UpdateRequired` on the reconnect after the server's
restart, and the app set `mustUpdate`, but `UpdateGate` was the `home` route:
a pushed chat or game route stayed on top and hid it. `MustUpdateCover` now
wraps the navigator in `MaterialApp.builder` and keeps it mounted, offstage and
inert, so Retry returns to the open screen.

On the core side the minimum can only change with a server restart, which ends
every stream, so the reconnect is where a running app hears it. The engine now
also treats an update-required stream end or step error like a refused
connect, so a refusal is never just logged. One-off `Client` RPCs (blob
download, admin calls) still surface it as the `UpdateRequired` error; they run
on the engine's session, which the restart has already dropped, so the
reconnect raises the screen first.

### D3: A removed user's DM shows as gone (G)

The spec decides it: DM closed on user removal keeps the history read-only, the
Chats list keeps closed DMs greyed at the bottom, and Remove a closed DM lets
the user swipe it away (synced to their other devices). The old referee was an
ordinary invite-registered user before `service-class-referee`, so a DM a
member opened with it is an ordinary DM. On bob's device that DM held no
messages; the server shows it closed when the user was removed. It is a
leftover of the migration, not a bug, and the fix is in the migration step:
the owner's runbook now says members may see that closed DM and can swipe it
away. Hiding it automatically would need the client to know a removed user was
the referee, which it cannot tell reliably once the old game groups close.

### D4: The app version is raised in a release PR (H)

the owner's runbook (Ship an app release) raises `app/pubspec.yaml` in its own
step, and the history shows `chore(release): bump …` PRs (#137, #157, #166,
#187). Feature PRs do not bump it. The referee migration's step 5 already says
to raise the minimum and release the app; that release PR must raise the
version above the minimum first.

### D5: A failed registration is not sent (I)

On the iPhone's first launch after the upgrade it queued its sealed
registrations, then learned from a `Profile` sent earlier by Bob's other device
that games were off. The outbox failed them ("games are off"), but the group's
`sent_fingerprint` had been written when they were queued, so nothing was due
once games came back on and the referee never heard from that phone. When the
outbox fails a `SealedToReferee`, the engine now clears that group's
`sent_fingerprint` and marks game push dirty; the registration check skips
while games are off and sends it again once they are on. Writing the
fingerprint only on the server's accept was the alternative; it adds a second
write path for one rare case, so it was not taken.

## Risks / Trade-offs

- The navigator stays mounted under the blocking screen: its tickers are off
  and it takes no focus, so nothing runs or reacts there.
