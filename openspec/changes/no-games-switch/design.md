## Status

The owner accepted every recommendation on 2026-12-19 ("Accept all recs"). Each
decision below is final, and none is left open.

## Context

Games reach a user in two ways:

- **Inline games** in a DM, the lobby or a named group. These are `GameEvent`
  bodies, always `silent`. A `GameStart` names invitees and open seats, and anyone
  in the conversation can spectate.
- **Game groups:** named groups that also carry `0xF0A4`. The host admin adds
  the players and the referee (`refereed`, a federated `@peer` member that folds
  and scores every game). With `referee-game-push` (#196), each device also seals
  a push registration to the referee, carrying its per-user `MY_TURN` /
  `EVERY_MOVE` setting.

Facts that shape this design:

- `Client::set_profile` sends the `Profile` through `send_content`, which queues
  it to the **lobby only** (`MAIN_CHAT`). Every member and every one of the
  user's own devices is in the lobby. The referee is not: it joins only the game
  groups that add it.
- Under the commit authority rule, a non-admin member of a named group can remove
  its own user's *other* devices, but no device can commit its own removal
  (RFC 9420: a Commit cannot remove the committer's leaf). So a user cannot
  leave a named group, and therefore a game group, on their own today.
- `games-engine` already ignores a named invitee's `Resign` before activation
  (`apply_resign` returns false). The comment says it is "recorded", but nothing is
  stored. An unanswered DM invite therefore waits forever.
- The mute set lives on the server (`Prefs.SetMutePref`). Anything stored the same
  way would show the server the bit.

## Goals / Non-Goals

**Goals:**
- One global switch per user that keeps games away from them everywhere.
- The chat server learns nothing it does not already learn.
- The referee never receives the setting.
- No change to commit authority and no new invariant.

**Non-Goals:**
- Per-conversation opt-out.
- Erasing past results from the referee's store.
- Hiding a member's games from *other* users (spectating stays as it is).

## Decisions

### D1: One global switch, off means "no games for me"

The Profile tab gets a "Games" switch, on by default. Off sets `games_off = true`.
There is no per-conversation variant: the request is a person-level opt-out, and
per-chat state would need its own sync. Turning games back on clears the flag,
and the user can be invited again. Nobody re-adds them to game groups
automatically.

### D2: The setting travels in the `Profile` (Q5)

| Option | Own devices agree | Others can respect it | What the chat server sees |
|---|---|---|---|
| Device-only | no | no (only by the device declining) | nothing |
| Own devices only, server-stored like the mute set | yes | no | **the bit itself**: rejected |
| Own devices only, E2EE self-relay (`device-history-sync`) | only while two are online | no | one self-addressed routed message |
| **`Profile.games_off` (chosen)** | yes, via the lobby | yes | one lobby application message, the same shape as any profile or pet edit |

The `Profile` is the existing E2EE user-owned settings channel (`pet_share` set
the precedent). It reaches the user's own devices and every member, because all of
them are in the lobby. Only the user's own devices may set it (message-content:
User-owned profiles). A device adopts it from its own user's newest `Profile`.
A `Profile` without the field leaves the stored value alone, so an older device
editing a display name cannot flip it back.

What becomes visible: other **members** learn that the user turned games off. That
cannot be avoided once others are meant to respect the setting, and declining
invites would reveal it anyway. The **server** learns nothing new: it already sees
lobby application messages and cannot tell a `Profile` from text. With
`message-padding` (#195) it cannot tell them apart by size either.

### D3: Others' devices respect it, and the user's device is the backstop (Q3)

```mermaid
flowchart LR
  A[Alice flips Games off] --> P[Profile games_off=true<br/>lobby, E2EE]
  P --> AD[Alice's other devices<br/>adopt it]
  P --> M[Members' apps<br/>picker hides Alice,<br/>DM game entry disabled]
  P --> ADM[Game-group admin device<br/>Removes Alice's leaves]
  S[(chat server)] -. sees one lobby message .- P
  R[referee] -. not in lobby, sees nothing .- P
```

There are two layers, because a client cannot stop being added or invited:

1. **Senders refuse.** An updated app leaves opted-out members out of the invite
   picker and the open-seat claim, disables "start a game" in a DM with one, and
   an admin device refuses to commit an Add of one into a game group.
2. **The opted-out device backstops.** It declines any `GameStart` naming its
   user (D6), never claims a seat, and stays silent in any game group it is in
   (D4).

Server enforcement was rejected: the server would need the bit.

### D4: Out of game groups through the admin's Remove (Q1)

The user cannot leave on their own (see Context). There were three ways out:

- **(a) A self-remove proposal committed by others.** This changes commit
  authority, an invariant, on the server and every client. Rejected as too heavy
  for this change.
- **(b) Stay a member, go dark.** The user's leaves stay in the roster, so the
  referee keeps holding them. It does not meet the goal on its own.
- **(c) Chosen: an admin device removes them**, with (b) in the meantime. An admin
  device (the host or a co-admin) that holds `games_off = true` for a member of a
  game group it administers commits a Remove of that member's devices. That is an
  ordinary admin Remove under the existing named-group rule. It adds no content
  to the group: the reason is shown only on the admin's own device ("Bob turned
  games off and was removed from Room"). Until then the opted-out device:
  - hides the room;
  - sends no `GameEvent`, `Profile`, `SealedToReferee` or text into it;
  - still processes commits so its MLS state stays valid.

If the opted-out user is an admin of a game group, the switch refuses to turn
games off. The user must first close that room or hand admin to a co-admin
(`co-admins`), because no other device may remove them.

```mermaid
sequenceDiagram
  participant B as Bob's phone (games off)
  participant L as lobby
  participant H as Host admin device
  participant G as game group "Room"
  participant R as referee
  B->>L: Profile{games_off: true}
  Note over B,G: Bob hides Room and sends nothing into it
  L->>H: Profile delivered
  H->>G: Commit Remove(Bob's leaves), no reason in content
  G->>R: Commit delivered (an ordinary removal)
  R->>R: drops Bob's registrations (referee-game-push)
```

### D5: Hidden in normal chats (Q2)

On an opted-out user's devices, the app shows no inline game card, pinned game
bar, full-screen board, "start a game" attach entry, game-over notification or
spectator view. Game invite cards stop counting as unread. The core still stores
and folds `GameEvent`s, because that costs little and lets games show again if
the user turns them back on. Rendering is the only gate, and the core reports
`games_off` so the app does not decide it alone.

### D6: Declining an invite uses `GameResign`

A `GameStart` naming an opted-out user gets one `GameResign` from that user's
device, sent once per game by the first device that sees it. Nothing new goes on
the wire: the reply is `silent`, ordinary game traffic. The engine gains a rule:
a named invitee's resign before activation closes that seat. If fewer than two
players can still take part (the starter, the un-declined named invitees and the
open seats), the game is cancelled. It finishes with no contest, the same as a
starter's pre-activation resign.

Older apps keep ignoring the decline. For them the game stays "waiting", but they
cannot activate it either: the closed seat never joins. So the two sides differ
only in the label, never in board, turn or result.

### D7: What the referee can and cannot see (Q4)

The referee is a member only of game groups. It **never receives**:
- the `games_off` field (lobby-only);
- a `Profile` from the opted-out device in a game group (D4 sends none);
- any registration or setting after the opt-out.

It **still sees**, and this cannot be avoided while it is a whole-group member:
- every game event and result from before the opt-out, plus its own result and
  stats rows;
- the admin's Remove commit of the user's leaves, and its timing;
- if an old admin app adds the user anyway: the Add, and then silence from that
  user until an updated admin removes them.

A referee that watches many groups could guess from the user being removed from
all of them at once. That is a timing inference, not a disclosure, and it is the
same thing an admin's manual removal shows. Past results stay. Erasing them would
need a "forget me" message to the referee, which the referee would see. That is
left as a follow-up.

### D8: Going opt-out resigns unfinished games

The switch first lists the user's unfinished games. After the user confirms, the
device sends one `GameResign` per game, and only then sends the `Profile`. A
pending invite is declined (D6), and an active game is resigned under the
existing rule. Without this, opponents would wait on a player who can no longer
see the board. Resigning in a game group happens before the admin's Remove, so
the referee sees an ordinary resign.

### D9: Game pushes follow from leaving (alignment with `referee-game-push`)

An opted-out device sends no `SealedToReferee` while opted out. Once removed from
the group, the referee drops its registrations (game-push: The referee forgets
departed devices). Before the Remove lands, the referee may still push the old
registration for that group's games. D8's resign means none of those games has
Bob as a player, and the referee pushes only players. So no game push reaches
him. The "Game notifications: My turn / Every move" setting is hidden while games
are off. The no-games switch overrides it; it does not change it.

### D10: Server and invariants

No server change. The server sees a lobby message, then later a few admin Remove
commits in named groups, as with any admin moderation. Whether a named group is a
game group is what the server could already know (game-referee D5). This change
adds no field, no RPC, no stored value and no new commit kind. Commit authority
and every invariant in `openspec/config.yaml` stay as they are.

## Risks / Trade-offs

- **The admin is offline or on an old app:** the opted-out user stays a silent
  member of a game group for a while, so the referee still holds their leaves.
  Mitigation: the device sends nothing there, and the admin's app removes them on
  its next run.
- **Members learn the setting:** this is intended. The switch says "Others will see
  you don't play games."
- **Timing inference** by the server or the referee from a burst of removals: the
  same as manual moderation, and accepted (D7, D10).
- **Old apps** can still name the user. The device declines automatically, and
  only the label differs (D6).

## Migration Plan

App release only. An older app ignores `Profile.games_off` (an unknown field).
Nothing needs migrating: absent means games on.

## Implementation notes

No spikes were planned for this change.

- **Own setting applies at once.** `set_games_off` stores the setting with
  `games_off_at` = now before the `Profile` is accepted, so the switch and the
  hidden views follow at once. The resigns it queues first carry an earlier
  `created_at`. The outbox backstop only holds back game-group messages
  queued after `games_off_at`, so those resigns still go out.
- **Where the rules run.** The pure verdicts are in `client::games::opt_out`.
  The engine's `games_off` pass runs on a received `Profile`, a game card or
  game update, an own `Profile` that changed the setting, and at upkeep. It
  declines invites outside game groups and queues one admin `RemoveFromGroup`
  per opted-out member of each administered game group, deduplicated in
  memory. `Client::queue_content_with` refuses with `GamesOff`, and the
  outbox fails a held message the same way.
- **Member flags.** Instead of a flag on every contact and member view, the
  bridge offers `user_games_off(user)`. The pickers and the DM entry ask it per
  user. Smaller bindings, same behaviour.
- **Joined invitees (owner: "Fix both", 2026-12-20).** A named invitee who
  joined a waiting game and then resigns before activation now declines too
  (spec: la-pipopipette, A named invitee declines before activation, widened
  from "before joining"). Without this, a user who turned games off while
  waiting stayed in the roster until the game activated.
- **Admin removal retries and reports what landed (owner: "Fix both").** The
  pass keeps a pending entry per `(game group, member)` while the Remove is
  queued or committing, and re-queues it on a later pass once that Remove is no
  longer queued or in flight and the member is still there, so no restart is
  needed. `GamesOffRemoved` is emitted only after this admin device's own
  Remove of the member has merged. If the member is already gone because
  a co-admin's Remove won, it commits nothing and shows no notice.
- **3.8** `referee-game-push` has not landed here: there is no
  `SealedToReferee` to suppress yet.
