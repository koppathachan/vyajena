## Context

"Old app" means any app before 1.21.0. Three things keep such an app in the picture:

```mermaid
flowchart LR
  A[Old app connects] -->|minimum version| B[refused, sees the update screen]
  C[Old leaf stays in the groups] -->|not touched by the minimum| D[gated features stay off]
  E[Old content on phones and in history] --> F[must stay readable]
```

This change removes code for the first. The second and third keep theirs.

## Goals / Non-Goals

**Goals:** no code path that exists only for a connected app before 1.21.0; one name for
the oldest supported app; a plain answer to what happens with old devices in groups.

**Non-Goals:** raising the minimum on a running server; removing anybody's device; changing
the format of stored data; dropping the check that names who must update.

## Inventory

### Removed

| What | Where | Why it can go |
|---|---|---|
| Protocol versions 1 to 7 | `protocol/`, server, core, federation link | 1.21.0 speaks 8 |
| `server_knows_*` and the core's four flags | `protocol/`, `client/` | a server without DMs, groups, channels or presence cannot share version 8 |
| "Not available on this server" errors and `dmsAvailable`, `namedGroupsAvailable` | `client/`, `bridge/`, `app/` | same |
| Version gates on `PresenceUpdate` and `MembershipUpkeep` | `server/src/messaging/` | every stream speaks 8 |
| `Admin.CreateInvite` without an authorization, and the core's handling of a code the server made | `server/src/admin/`, `client/src/invites.rs` | 1.21.0 signs every invite |
| Link approval without the identity key, and the lookup at the server it needed | `client/` | 1.21.0 always puts the key in |
| "The server has no such call" answers for re-add, return and invite lookup | `client/` | version 8 servers have all three |

### Kept

| What | Why |
|---|---|
| Every database migration, and the one-time steps a core does after an update | a phone may go from any old version straight to the newest |
| `0xF0A1` to `0xF0AC` in the capabilities, and `RequiredCapabilities` | part of the group format; MLS needs them |
| The checks that every leaf lists `0xF0A6` (admin set), `0xF0AA` (pause), `0xF0AC` (inviters) | old leaves stay in groups (D2). OpenMLS refuses the commit anyway; the check says who is in the way |
| `0xF0A7`, `0xF0A8`, `0xF0A9` markers | their gates went with `referee-always-on`; a leaf without them is still renewed at once |
| `peopleWithOldApps`, "needs to update the app first", `holds_groups_back` | they name the person until the last old leaf is gone |
| The server's record of what each stored KeyPackage lists | a device that never came back still has its old KeyPackages stored; handing one out fails the add |
| Joining without a proof, and the waiting list | the server's own first invite, the reviewers' invite, invites made before this change (7 days), admin reset |
| Comparing safety numbers | admin reset, and people without a valid proof |
| "Needs a newer app version" placeholder | for the next message kind |
| Unpadded pictures, games once played in the chat itself, reactions no longer offered | they are in people's history |
| `Profile.games_off` | 1.21.0 reads and writes it itself |
| Empty `group_id` for the lobby in `RequestReadd` | 1.21.0 sends it so |
| `CreateDmRequest.member_ref_proof` being optional | a linked device has no identity key and cannot make one |
| `UNSPECIFIED` account class read as a user | the safe reading of an unknown value |
| Minimum version, its exemptions, the update screen | the mechanism this rests on |

So little code goes: what is left of old-app support is mostly version numbers. The larger
part of the work is done by the minimum version and by old devices leaving the groups.

## Decisions

### D1. The oldest supported app is a constant, and the server only warns

`protocol::wire_transport::app_version::OLDEST_SUPPORTED_APP` is `1.21.0`. The server
compares its `[app] min_version` with it at startup and warns when it is unset or lower.

- *Rejected: the server applies 1.21.0 by itself.* Installing the server would then lock
  people out, with nobody having decided it that day. The minimum stays the owner's switch.
- *Rejected: refuse to start.* A forgotten line would take the chat down.
- **What happens if the server is deployed too early:** an app from 1.15 to 1.20 finds no
  shared protocol version and does not connect, *without* the update screen. Nothing is
  lost, but the person sees no reason. Hence the order in D5.

### D2. An old leaf in a group is safe

The new code meets old leaves in every group until D3 is done. By case:

| Question | Answer |
|---|---|
| Crash? | No. A leaf's capabilities are read as a list; a missing entry is "no". |
| Split group? | No. Whether a commit is allowed depends on the leaves in the tree, which all members share. None of those checks changes here. |
| A way around the invite proof? | No. The proof is checked against the tree, the admin set and the inviter list. An old leaf only prevents the list, so *fewer* people may let somebody in: the lobby's admins, and only with a proof or after comparing numbers. |
| An old admin app that adds on the server's word? | Its device cannot connect once the minimum is live. That, not this change, closes the gap. |
| What is off meanwhile? | "Any member's phone lets people in", pausing quiet devices, coming back alone, and a second admin in groups where the leaf lacks `0xF0A6`. |

A client test covers it end to end: a lobby with an old leaf chats on, refuses the inviter
list naming the person, and keeps a person without a proof waiting; when the old device
updates it is the same device of the same person, and the list can be set.

### D3. How an old device leaves (owner decides)

**The normal way out is the update.** The device keeps its keys, its account and its
history. On its first connection the new app renews its leaf in every group, and nothing
holds the group back any more. Nobody has to do anything for it. If it was away for so long
that it cannot follow the group, another member's phone adds it back without a question.

For a device nobody updates (a drawer phone, a sold tablet):

| | Who acts | What it costs |
|---|---|---|
| **A. A person takes it out (recommended; works today)** | its own user in Your devices, or an admin with Evict in Quiet devices | a tap; the admin sees it only after 30 days of silence |
| B. The server revokes it after a set time | nobody | people lose devices without anybody deciding; a user's first device holds their identity, so they need a new invite and everybody sees a changed key |
| C. An admin's phone removes only the leaf | nobody | a new kind of removal in the commit rules; without its leaf the person is no longer vouched for and may have to compare numbers |

Recommendation: **A**, and no new rule. Waiting is harmless (D2): the features that stay
off are conveniences, and the gap they relate to is closed by the minimum. The minimum
already makes such a device quiet, so after 30 days it is listed as "Its app is too old,
which holds its groups back", with Nudge and Evict beside it.

What to know before evicting:
- **A linked device:** its user links it again. Account and other devices are untouched.
- **A person's first or only device:** it holds their identity. Afterwards they need a new
  invite, under the same username, and others are asked to trust the new key. Ask the
  person to update instead, and evict only what is really gone.
- **The owner's own devices** cannot be evicted; the owner unlinks them in Your devices.

If the owner wants it sooner than 30 days: list an outdated device as soon as the minimum
refuses it. That is a small addition to `Admin.ListQuietDevices` and removes nobody. It is
not built here.

### D4. What a person on an older app sees

```
opens the app → full-screen "Update" with a button to the store → updates → same account
```

- Every app that can connect today (1.15 or newer) has the screen; the server's refusal shows
  it as well, also in the middle of a session.
- Chats already on the phone are not deleted; they are back after the update.
- Messages sent meanwhile wait at the server for up to 30 days.
- Mac and directly installed Android apps get no store update. They need a build to be
  offered to them before the minimum is raised.
- Nothing new can get stuck: the change adds no waiting state.

### D5. Order of rollout

```mermaid
flowchart LR
  S["Both stores serve 1.21.0<br/>to everybody"] --> M["Minimum 1.21.0 live<br/>chat, game and review server<br/>server 0.17.0 as it is"]
  M --> V["Server 0.18.0 with this change<br/>referee from the same release"]
  M --> P["App 1.22.0 with this change"]
  M --> L["Old leaves leave:<br/>updates, then Evict (D3)"]
  L --> I["Owner confirms the inviters"]
```

| Part | Needs the minimum first? | Why |
|---|---|---|
| Protocol 8 only, server side | **yes** | D1 |
| Signed invites only, server side | **yes** | a 1.20 admin could not invite any more |
| Core and app side | **yes** | a 1.20 phone's link approval is refused by a new phone; the server must be 0.17.0 or newer, which it is |
| Startup warning, comments | no | |

The version numbers are proposals. Server and app may come in either order after the
minimum: 0.17.0 and 0.18.0 both speak version 8, and so do 1.21.0 and 1.22.0.

**Until the minimum is live, no server may be released from a `main` that holds this
change.** If a server fix is needed before that, it is made from `server-v0.17.0`.

Going back: install server 0.17.0 again. There is no migration, and it serves both apps.

### D6. Linked servers, the referee, the review server

| | What it needs first |
|---|---|
| Linked server | server 0.17.0 or newer. The link uses the same version list, so an older one shares no version and the link closes. It does not need this change. Each server sets its own minimum; one does not enforce another's. |
| Referee | built from server release 0.17.0 or newer. **The minimum does not cover it:** a service account is exempt. An older one would be refused by version, and no game could start. Install it from the same release. |
| Review server | the same minimum, and 0.17.0 or newer. The build a reviewer gets must be 1.21.0 or newer, or they see the update screen. An invite in a store form made by an app before 1.21.0 stops being useful; the reusable one stays. |

### D7. What the new device trusts when linking

An approval from 1.21.0 always holds the user's identity key. Without the fallback a new
device never takes its own user's key from the server. The owner's key stays optional in
the approval: a phone that does not know the owner yet cannot name them.

### D8. "New DM" no longer waits for the first connection

The app hid "New DM" and "New group" until the server's versions were known, which looked
like a missing button on a cold start. Now they are always there. Opening a DM without a
connection fails at once with the usual "no connection" text, and nothing stays waiting.

## Risks / Trade-offs

- [The server is deployed before the minimum] → D1: people on 1.15 to 1.20 cannot connect
  and get no reason. Startup warning; D5; stated in the pull request.
- [An old referee is left running] → games stop. It is part of the same install; check it.
- [An old invite without a proof is still open] → works as before: the person waits and an
  admin compares numbers. Such invites end after 7 days.
- [An outdated device is never evicted] → the group keeps today's behaviour. No data is at
  risk.

## Migration Plan

No database change on either side. Order and way back: D5.

## Open Questions

1. D3: A, B or C. Recommended: A.
2. D5: the day the minimum goes to 1.21.0.
