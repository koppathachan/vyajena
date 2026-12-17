## Context

Each device tracks its own read state. The read cursor (what is read, driving the
unread badge) and the unseen-mentions set (client-runtime: Unseen mentions) live in
the device's local sealed SQLite and are never shared. Live messages reach every
device (message-delivery: Per-device queues), so each device independently decides
what is read — and they diverge across a user's devices.

Mute already converges (per-chat and whole-app mute are server-side per-user
markers, change `mute-notifications`), and presence is a server-stored per-user
status. Both let the server hold per-user metadata. The owner has decided read
state must NOT follow that pattern: read positions stay zero-knowledge to the
server (owner, 2026-12-05). So the design is the self-addressed E2EE signal (D3),
not the presence-shaped server marker (D2).

## Goals / Non-Goals

**Goals:**
- Converge the per-conversation read cursor and mentions-seen across a user's own
  devices, so an unread badge cleared on one device clears on the others and a
  dismissed notification does not re-appear.
- Keep the server zero-knowledge about read positions.

**Non-Goals:**
- Server-stored read markers (D2, rejected by the owner).
- Converging read state to *other* users (read receipts to a peer are a separate
  product question, out of scope).
- History backfill — that is `device-history-sync`.

## Decisions

**D3 — Zero-knowledge E2EE read-state sync (CHOSEN).** When a device advances its
read cursor or marks a mention seen in conversation C, the core emits a read-state
signal — a small payload `{conversation, last_read_server_seq, mentions_seen}` —
encrypted to the user's own other devices and sent as a self-addressed message the
server only routes. The server cannot read it (it is ciphertext, like any message),
so no read position is ever exposed. Receiving devices merge it **monotonically**:
`last_read = max(local, received)`, and clear mentions at or below the received
cursor. This matches Signal's sync-message model and reuses the own-device fanout
that already works (message-delivery: the sender's own other devices receive a
message).

**D2 — Server-stored per-user read marker (REJECTED by owner).** Cheaper (reuses
the presence/mute machinery) but the server would learn per-conversation read
positions. The owner rejected that exposure; recorded for the trail.

**Granularity.** One per-conversation last-read `server_seq` plus the mentions-seen
set. `server_seq` matches the existing ordering model and is enough to clear the
badge and interleave correctly. Finer (per-message) is unnecessary.

**Monotonic, idempotent merge.** Read state only ever moves forward. A received
signal older than the local cursor is ignored; re-delivery is a no-op. This avoids
flapping when two devices read concurrently.

**Notification dismissal.** Falls out of the converged read cursor: when device A's
read advances past a message, device B — on applying the signal — clears that
message's unread state and its pending notification/badge. No separate mechanism.

```mermaid
flowchart TD
    R[Alice reads chat C on her phone up to seq N] --> E[Phone encrypts read-state signal to Alice's own devices]
    E --> Q[Server routes ciphertext only - learns no read position]
    Q --> T[Tablet receives signal]
    T --> M[Merge monotonic: last_read = max local, N; clear mentions <= N]
    M --> B[Tablet clears the unread badge and the pending notification]
```

## Risks / Trade-offs

- **A device offline when read state changed.** → It converges at its next
  overlap with another own device (B9: the connect exchange). If the user's
  devices are never online together it does not converge; accepted (owner,
  2026-12-17). Convergence never blocks connect.
- **Concurrent reads on two devices.** → Monotonic max merge; both converge to the
  furthest read with no regression.
- **More client work than a server marker.** → Accepted: it is the price of
  zero-knowledge, which the owner requires. It reuses existing own-device fanout,
  so the surface is a new signal kind plus emit/merge, not new transport.
- **Signal volume.** → Coalesce rapid cursor advances (debounce) under a
  `protocol/` bound so scrolling does not emit a storm of signals.

## Open Questions

Both resolved on 2026-12-17: keying by B9, mentions by B11.

- **Keying to own devices** — encrypt per own-device-session vs a user-scoped
  self-key. Settled in the proto-first step; both keep the server blind.
- **Mentions-seen representation** — a set of message ids vs "all mentions <=
  cursor seen". Resolve in the proto step; the cursor-based form is smaller and
  usually sufficient.

## Build decisions (2026-12-17, owner)

**B9 — Transport: the same-user relay, exchange on connect plus live push.** The
server already relays `HistoryRequest`/`HistoryBundle` between a user's own
connected devices and retains nothing (`device-history-sync` B2). Read state uses
the same rule with two new stream frames:
  - `ReadStateRequest` (device -> its own other connected devices): sent on every
    connect (the already-connected devices answer, so one request is enough
    for both sides to converge). Carries a
    `request_id` and a fresh HPKE public key, like `HistoryRequest` (B1 there);
    the keypair lives in memory only.
  - `ReadStateUpdate` (device -> one own device): the sender's read state, HPKE-
    sealed to the recipient's latest key and signed with the sender's device key,
    verified as in `device-history-sync` (same user, pinned leaf). Sent in answer
    to a request (all conversations) and, while connected, as a live push after a
    read (only the changed conversations, debounced under a `protocol/` bound).
    An answer also carries the answerer's own fresh public key, so the requester
    can push back: both devices converge on any overlap.
  A device whose key is not known (no exchange yet this session) is skipped; it
  catches up at its next exchange. *Rejected:* an MLS application message in the
  group (every member, not only the user's devices, could read the read position);
  a durable per-device server queue (new storage, TTL and sweep; owner chose
  against it for now).

**B10 — The cursor is a `server_seq`.** The local read mark (`chat_reads.
read_up_to`) is a local id, different on every device. A device sends, per
conversation (group id), the `server_seq` of the newest message at or below its
mark. A receiver advances its own mark, never backwards, to its newest row whose
`server_seq` is at or below the received one. Same form as the history bundle's
read mark (`device-history-sync` B7).

**B11 — Mentions are cursor-based.** `mention_unseen` rows at or below the
converged mark are cleared; no message-id set is sent. Resolves the open question.

**B12 — Agrees with the one unread rule.** `unread_in` and `games_waiting_in`
(change `notification-fixes`) both count from the read mark, so advancing it from
a received update clears the message count and the games waiting on the user
exactly as a local read does. Muted and closed chats keep their own counts and
stay out of totals; no change here.

## Implementation notes (2026-12-18)

```mermaid
sequenceDiagram
    participant T as Tablet (connects)
    participant S as Server (relay only)
    participant P as Phone (online)
    T->>S: ReadStateRequest(key_T, sig_T)
    S->>P: ReadStateRequest(key_T, sig_T, requester = tablet)
    P->>S: ReadStateUpdate(seal_key_T(all marks + key_P), sig_P)
    S->>T: ReadStateUpdate(..., source = phone)
    T->>S: ReadStateUpdate(seal_key_P(all marks + key_T)) [key_P was new]
    S->>P: ReadStateUpdate(...)
    Note over P: local read -> after PUSH_DELAY
    P->>S: ReadStateUpdate(seal_key_T(changed marks))
    S->>T: ReadStateUpdate(...)
```

- **Frames (B9).** `ReadStateRequest { recipient_hpke_key, signature, requester }`
  and `ReadStateUpdate { recipient, sealed, source }` on the `Connect` stream;
  the sealed `ReadStatePayload { reads: [ConversationReadMark { group_id,
  channel_id, read_up_to_seq }], reply_hpke_key }` in content.proto. A
  conversation is a group id, plus a 16-byte channel id for a channel of the
  channels group, so channel marks converge too.
- **No `request_id`; the request is signed instead (deviation from B9's text).**
  The fresh key itself identifies the exchange, and an answer is bound to it by
  the sender's signature over `kem | ciphertext | recipient key`. Unlike
  `HistoryRequest`, the request carries the requester's signature over its key
  (`protocol::read_state_sync::request_transcript`), checked against its leaf
  credential, so a server cannot swap in a key of its own and read the answer.
  Replaying an old request is harmless: nobody holds its private key.
- **One keypair per connection.** Made on connect, in memory only, and carried
  in the request and in every update this device sends (`reply_hpke_key`). A
  device pushes its own marks back to a key it learns from an answer, so one
  request converges both sides; a key it already knew triggers nothing, so
  there is no echo loop. A merged update is never pushed on.
- **Re-asked after a join.** An own device ignores a request from a device it
  shares no group with, which is the case for a freshly linked device at its
  first connect. The engine sends the same request again on each group join
  (the `RequestHistory` effect), once it can be verified.
- **Push (debounce).** `protocol::read_state_sync::PUSH_DELAY` (1 s): every
  chat read within that window of the first unsent read goes in one push
  (`client::engine::step::ReadPush`), to each own device whose key is known.
  With none known the reads are dropped; the next connect's exchange carries
  them.
- **Merge.** `protocol::read_state_sync::merge_mark` (forward only) then
  `mark_chat_read_through_seq`; when the mark moved, `mention_unseen` rows at
  or below it clear (B11) and the engine emits `ChatRead` for the chat and one
  `ChatsChanged`, the events the app already uses for a local read (badges,
  mention marks, posted notifications, the app badge). A mark is taken only for
  a group this device holds and the sender's device is a member of; an
  unknown channel is skipped. A mark beyond the newest message this device
  holds is remembered in memory and applied again when a message of that chat
  arrives, before the app hears of it, so a message read elsewhere does not
  arrive unread.
- **Mentions on the reading device.** A local read still leaves the local
  mention flags to the app (client-runtime: Unseen mentions); only a received
  mark clears mentions by cursor.
- **macOS.** The desktop is one more device of the user and runs the same core
  path. The app on macOS has no OS notifications to dismiss (no native
  `vyajena/push` handler; desktop-macos-runtime: Persistent connection without
  push), so on macOS convergence shows as the chat list's badges and mention
  marks; `NotificationService` reacts to the same events on every platform.
