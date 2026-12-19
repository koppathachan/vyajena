## Why

Some members do not want games at all: no invite cards, no pinned game bar, no
game rooms, no game pushes. Today there is no way to say so. Anyone can name
them in a `GameStart`, an admin can add them to a game group, and a game group's
referee then holds their devices' leaves and, with `referee-game-push`, their
push registrations.

The owner wants a per-user opt-out that keeps the chat server blind and adds no
server-visible metadata unless the owner accepts it.

## What Changes

- **One switch per user:** "Games" on the Profile tab, on by default. Turning it
  off is the user's "no games for me".
- **Where it lives:** a new `Profile.games_off` field. `Profile` already travels
  encrypted, only in the lobby. So the user's other devices and every other
  member learn the setting, and the chat server learns nothing new. The referee is
  never a lobby member, so it never receives it.
- **Out of game groups:** an admin device that learns a member turned games off
  removes that member's devices from every game group (`0xF0A4`) it administers.
  It uses the existing admin Remove, sends no reason into the group, and refuses
  to add an opted-out member. Until an admin acts, the opted-out device stays a
  silent member: it hides the room and sends nothing into it.
- **Hidden in normal chats:** in DMs, the lobby and named groups, the opted-out
  user's app hides game cards, the pinned game bar, the "start a game" entry and
  game notifications.
- **Declining:** the opted-out device declines any game that names its user, with
  the existing `GameResign`. The engine gains one rule: a named invitee's
  pre-activation resign closes that seat, and cancels the game if fewer than two
  players can still take part.
- **Others' devices respect it:** the invite picker leaves out opted-out members,
  and in a DM with one the "start a game" entry is disabled.
- **Going opt-out:** the switch first resigns the user's unfinished games, after a
  confirmation. While the user is an admin of a game group it stays on until
  they close that room or hand admin to a co-admin.
- **No game pushes:** an opted-out device sends no `SealedToReferee` registration.
  Leaving a game group already makes the referee drop it (`referee-game-push`:
  the referee forgets departed devices).

No server change, no invariant change, and no new server-visible field or RPC.

## Capabilities

### New Capabilities
- `no-games`: the per-user switch, how it spreads, what it hides, how game groups
  and invites respect it, and what the referee and the chat server can and cannot
  see.

### Modified Capabilities
- `message-content`: ADDED "No-games setting travels in the profile".
- `la-pipopipette`: ADDED "A named invitee declines before activation".

## Open decisions (for the owner)

Each comes with a recommendation (design D1–D9):

1. **Q1, game groups:** opting out removes the user from game groups, through an
   admin device's Remove. Recommended: yes (D4).
2. **Q2, normal chats:** hide game cards, the bar, the entry and notifications
   there too. Recommended: yes (D5).
3. **Q3, blocking others:** other members learn the setting through the `Profile`
   in the lobby. Their apps refuse to invite or add the user, and the user's own
   device declines and stays silent as a backstop. Recommended: yes (D3, D6).
4. **Q4, the referee:** it never receives the setting. It still sees past games,
   the Remove commit and its timing (D7). Recommended: accept.
5. **Q5, where it lives:** in the `Profile`, shared with own devices and other
   members. The server sees only a lobby message like any profile edit.
   Recommended: yes, over device-only or own-devices-only (D2).
6. **Going opt-out resigns unfinished games** after a confirmation (D8).
   Recommended: yes.
7. **A game-group admin cannot opt out** until they close their rooms or hand
   admin to a co-admin (D4). Recommended: yes.
8. **Past referee results and stats stay** in the referee's store (D7).
   Recommended: keep. A "forget me" would be a later change.

## Proto files

- `proto/vyajena/v1/content.proto`: `Profile.games_off = 10` (`optional bool`).
  Nothing else; `GameResign` is reused for declining.

## Impact

- **proto + pbgen**: one field; regenerate the three `pb.rs`.
- **games-engine**: the decline rule (pre-activation resign by a named invitee).
- **client/**: store column and merge for `games_off`; `set_games_off`; hide and
  decline logic; the silent-member rule in game groups; the admin auto-Remove and
  add refusal; no `SealedToReferee` while opted out.
- **bridge/** + regenerated bindings; **app/** (the switch, its confirmation,
  hiding game UI, the picker filter, the DM entry state).
- **Server, relay, refereed, protocol limits**: unchanged. No deploy beyond an app
  release.
- **Depends on** nothing to build. It aligns with `referee-game-push` (#196)
  wherever that change mentions registrations and settings.
