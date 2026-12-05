## Context

`presence` makes status a per-user, manual, server-authoritative value (change
`manual-presence`). The server stores it in `presence` (SQLite,
`0011_presence.sql`), writes it only from a `SetPresence` by the user's own
authenticated device, and broadcasts a `PresenceUpdate` plus a connect snapshot.
Both the broadcast recipients and the snapshot come from
`presence::co_member_usernames`, whose SQL ends `AND d2.username <> ?1` — it
deliberately excludes the user themselves. That is correct for showing *other*
people's dots, but it means a user's own devices never hear the authoritative
value, so they disagree about the user's own status until the app is restarted
(and even then each reads only its local last-set value). The client already
applies `PresenceUpdate` under a latest-`updated_at`-wins rule.

## Goals / Non-Goals

**Goals:**
- A user's own devices converge on the server's stored status: a change on one
  device is reflected on the others, and a connecting device shows the
  authoritative value at once.
- Reuse the existing `PresenceUpdate` frame and the client's latest-wins rule; no
  new wire field and no protocol-version bump.

**Non-Goals:**
- Per-device presence (status stays per-user).
- Deriving status from connection, reads or activity (still forbidden).
- Any change to who among *other* users may see the status.

## Decisions

**D1 — The server adds the setter's own user to the recipient set.** On a
`SetPresence`, after storing, the server fans the `PresenceUpdate` to co-members'
connected v4+ devices (unchanged) and to the setter's own connected v4+ devices.
This is a recipient-set widening at the one broadcast site, not a new message.
The broadcast reaches the sending device too (the spec's "need not echo" permits
it); that echo is deliberate — it carries the server's `updated_at`, which the
sender stamps onto its own stored value so later snapshots never look newer and
re-fire. Alternative — have the client poll its own status — was rejected: it is
racy and the server already has the authoritative value and the stream list.

**D2 — The connect snapshot carries the connecting user's own status too.**
`snapshot_frames` appends one `PresenceUpdate` for the connecting user from their
stored value, in addition to the co-member frames, so a freshly opened device
renders its own toggle and dot from the server rather than from local state.

**D3 — The client applies a self `PresenceUpdate` into the own-presence flag.**
When a `PresenceUpdate` is about this device's own user, the core applies it to
`self_presence` (not the peer table) and emits `PresenceChanged { user: None }`,
which the app already maps to a refresh of `myPresence` — the value the Profile
toggle and profile-tab dot bind to. `self_presence` gains an `updated_at_ms`
column so the same latest-`updated_at`-wins rule as peers applies; a pending local
change (its `dirty` bit) is never overwritten, so an unsent local toggle wins
until it is sent and the server's echo stamps its `updated_at`. A stale older
frame is ignored, so a snapshot cannot revert a newer change. The app side needed
no change — `core_service` already refreshes `myPresence` on a userless
`PresenceChanged`, anticipating "a change from another of the user's devices".

```mermaid
sequenceDiagram
    participant Ph as Alice phone
    participant Sv as Server
    participant Tb as Alice tablet
    Ph->>Sv: SetPresence{OFFLINE}
    Sv->>Sv: store alice=OFFLINE @ updated_at
    Sv-->>Tb: PresenceUpdate{alice, OFFLINE}
    Note over Tb: latest-wins → myPresence=OFFLINE, toggle+dot update
    Sv-->>Ph: PresenceUpdate{alice, OFFLINE} (echo)
    Note over Ph: dirty cleared on send → stamps updated_at, no change event
```

## Risks / Trade-offs

- **A device offline when the change happened.** → It is not sent the live update,
  but D2's connect snapshot gives it the authoritative value on its next connect,
  so it still converges.
- **Extra fan-out traffic.** → One extra frame per the user's own connected
  devices per change; presence is low-rate and unqueued (state, not a message), so
  the cost is negligible.
- **Snapshot vs a newer live change racing on connect.** → The existing
  latest-`updated_at`-wins rule already resolves this; the self case uses the same
  path.

## Open Questions

- None. This corrects an exclusion; it does not change the status model.
