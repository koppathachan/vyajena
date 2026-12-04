## Context

Each device tracks its own read state. The read cursor (what is read, driving the
unread badge) and the unseen-mentions set (client-runtime: Unseen mentions) live
in the device's local sealed SQLite and are never shared. Live messages reach
every device (message-delivery: Per-device queues), so each device independently
decides what is read — and they diverge.

Two kinds of per-user state already converge across devices, which bounds the
design space:

- **Presence** — a per-user manual status the server stores and broadcasts
  (precedent for server-stored per-user metadata delivered to devices).
- **Mute** — per-chat and whole-app mute are server-side per-user markers (change
  `mute-notifications`), so muting on one device mutes everywhere already.

Read state is the same shape as those (per-user metadata, not content), so the
cheap option is to follow the presence/mute pattern — but that means the server
learns read positions, which presence/mute arguably already imply the server
knows (who is online, what is muted). The owner should decide whether read
positions are acceptable server-side metadata or must stay zero-knowledge.

## Goals / Non-Goals

**Goals:**
- Give the owner an invariant-respecting menu and the one real decision (what the
  server may learn), with the cheap presence-shaped option identified.

**Non-Goals (for this proposal):**
- Choosing the approach, or writing specs/tasks before it is chosen.
- Changing message content handling (read state is metadata; content stays E2EE
  and is never involved).

## Decisions

Options D1–D3; the owner picks one before this becomes build-ready.

**D1 — Status quo (per-device read state).** Each device keeps its own read cursor
and badges. Zero change, zero new server knowledge; the cost is divergent unread
badges across a user's devices. The honest floor if convergence is not wanted.

**D2 — Server-stored per-user read marker, own-devices-only (presence-shaped).**
The server stores a per-user, per-conversation last-read sequence and sends a
marker (new frame) to that user's own other devices on change, plus a snapshot on
connect — exactly the presence mechanism, reused. Cheapest convergence: it rides
the shape already built for presence and mute. Trade-off: the **server learns read
positions** (a sequence number per conversation — metadata, never content). This
is the key owner decision.

**D3 — Peer-to-peer E2EE read-state sync (zero-knowledge server).** A device
signals its read cursor to the user's own other devices through a self-addressed
message the server only routes and cannot read (encrypted to the user's own
devices). The server learns nothing beyond "a routed message exists". More client
work (encrypt/merge read cursors, handle a device offline), but preserves
zero-knowledge if the owner rejects D2's metadata exposure.

```mermaid
flowchart TD
    R[Alice reads chat on phone] --> M{Converge read state?}
    M -->|D1 no| P[Tablet still shows unread]
    M -->|D2 server marker| S[Server stores last-read seq → sends to Alice's own devices]
    M -->|D3 E2EE self-signal| E[Phone encrypts read cursor to Alice's own devices → server routes only]
    S --> C[Tablet clears badge]
    E --> C
```

## Risks / Trade-offs

- **D2 exposes read positions to the server.** → Metadata only (a sequence per
  conversation), in the same class as presence/mute; the owner decides if that is
  acceptable. If not, D3.
- **A device offline when read state changed.** → A connect snapshot (D2) or a
  catch-up self-signal (D3) converges it on next connect; never block on it.
- **Mentions-seen as well as the read cursor.** → Open decision 3; each extra
  signal adds a marker. The read cursor alone covers the unread badge.

## Open Questions

- The four Open decisions in `proposal.md` are owner-owed, with decision 2
  (server-metadata vs zero-knowledge) choosing between D2 and D3. No specs or tasks
  until then.
