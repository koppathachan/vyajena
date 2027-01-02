## Context

The change `drop-old-apps` removed what existed for a *connected* old app and kept what an
old *leaf* in a group needs. This is the second half, for the time when no such leaf is left.

## Decisions

### D1. Checks that only explain go; rules that decide stay

```mermaid
flowchart LR
  A["App: 'Bob must update first'"] -->|removed| X[gone]
  B["Commit rule: every leaf lists 0xF0AA / 0xF0A6"] -->|kept| Y[server and every client]
  C["OpenMLS: every leaf supports 0xF0AC"] -->|kept| Y
```

Each removed check ran before a commit was made, only to name who was in the way. The rule
itself is checked again by OpenMLS, the server and every receiving client. Those stay, for
two reasons:

- **A rule that some members check and others do not splits the group.** 1.21.0 checks them.
  They can go only when 1.21.0 is itself no longer supported.
- **They fail closed.** If an old leaf is left after all, turning something on is refused,
  nothing is committed and nobody is removed. A test covers it.

### D2. A new lobby starts with its owner as inviter

The inviter list (`0xF0AC`) is in the group context the owner's device builds at epoch 0. It
holds one name: the user that device is registered as, who is also the one name in the admin
set. Nothing in it comes from the server.

| Guarantee of `invite-proof` | Still holds because |
|---|---|
| The server's list is not taken over silently | the list never comes from `Admin.ListAdmins`; server admins that exist already are not on it |
| Who may invite is the same on every phone | it is in the group context, as before |
| A host cannot add itself | only a lobby admin's commit changes the list |
| A false lobby is refused | the joining phone checks who signed the Welcome, not the list |

The owner's invites counted before too, through the admin set. What the list adds is that a
member's phone may do the adding, and that the lobby records who left from the start.

- *Rejected: put the list into an existing lobby when the owner updates.* The server's list
  would be needed to know the server admins, and the spec requires the owner's confirmation.
- *Rejected: take the existing server admins when a lobby is made after an `admin-reset`.* At
  that moment the new owner's phone has only the server's word for who they are.
- **Server 0.17.0 accepts such a lobby:** it checks the admin set, the external sender, the
  one member and that there is no paused list. Tried against the server in this repository,
  whose check of a new lobby is unchanged since 0.17.0.

### D3. A server admin who is not on the list is shown

`promote_server_admin` asks the server first and commits the name second, so a connection
lost in between leaves a server admin whose invites nobody honours. After an `admin-reset`
the same is true of all server admins. The card on the Server admins screen names them and
offers "Add", which is the owner's confirmation of exactly the names shown.

### D4. One marker tells whether the own leaf is current

`own_leaf_is_current` asked for five markers. Every app that lists `0xF0AC` lists the four
before it, so it asks for that one. It stays, because a phone may update from any old version
straight to the newest, and its leaf has to be renewed then. The markers stay in the
capabilities: 1.21.0 and the server's record of KeyPackages know them.

### D5. What the app no longer reads stays on the wire

1.21.0 reads `GetSelfResponse.channel_games`, so the server goes on sending `true`.
`READD_OUTCOME_ALREADY_WAITING` keeps its number; the core treats it like any answer it does
not know. `Client::set_games_off` stays for the tests of a profile that hides every game;
only its unused bridge call goes.

## Risks / Trade-offs

- [Merged while an old device is still in a group] → turning a feature on fails with a
  technical message instead of a name. Nothing else changes. Hence the order in the proposal.
- [In a new lobby an app before 1.21.0 can never be added] → intended; the minimum refuses it.

## Migration Plan

None. An existing lobby changes only when its owner turns the list on.

## Open Questions

None for this change. The audit that came with it lists what has to wait for the owner.
