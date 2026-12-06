## Context

History in vyajena2 is per-device and local: each device decrypts messages and
stores them in sealed SQLite. The server holds ciphertext only, and only until
delivered; it is "never history". A device can decrypt only epochs from the one it
joined onward (`max_past_epochs = 0`). Two paths bring a device into a group with
no past:

- **Fresh link** (device-identity: linking). The new device is Added by a commit
  and gets a Welcome at the current epoch. `approve_link` on the identity device
  does `LinkDevice` + MLS Add, so the joiner is a full group member sharing the
  group secret — but with no messages before its join.
- **Re-add after inactivity** (group-membership: Automatic re-add). A device idle
  > `inactivity_timeout` (default 7 days) is Removed, then re-Added on reconnect;
  "messages from while it was inactive SHALL NOT be delivered to it."

The owner has decided these devices SHOULD see the user's existing history (owner,
2026-12-05), via the only invariant-respecting mechanism (D2 below).

## Goals / Non-Goals

**Goals:**
- Backfill a joining device with the user's existing text history for every group
  it belongs to, without the server ever holding history and without needing to
  decrypt pre-join epochs.
- Let the user choose full vs recent-only history at link time.
- Degrade safely: when no source device is online, complete the join and show the
  floor notice; backfill later.

**Non-Goals:**
- Transferring media bytes. Only blob references travel (owner decision 5).
- Making the server retain or replay history (rejected, D3).
- Converging read/seen state — that is `cross-device-read-state`.

## Decisions

**D2 — Peer-to-peer E2EE history transfer (CHOSEN).** When a device of user U
joins a group (fresh link or re-add) and has no local history for it, it sends a
**history request** naming the group and the user-chosen bound. Another device of
U that is online and holds the history answers with a **history bundle**: a
bounded window of that group's messages (text + metadata + blob *references*),
encrypted to the joining device and sent as a device-targeted message the server
queues to the joining device's queue only. The server routes ciphertext and never
sees plaintext, so "server never history" holds; the transfer is keyed directly to
the joining device, so `max_past_epochs = 0` is irrelevant (it is not MLS epoch
replay). The joining device decrypts, de-duplicates against any live messages it
already has, and merges by `server_seq`.

Why relay-forwarded and not direct device-to-device: the joiner already shares the
group channel and the relay already runs per-device queues, so the bundle rides
existing infrastructure. Direct P2P (LAN/WebRTC + NAT traversal/TURN) adds a whole
transport for no gain, since a source device must be online anyway. Rejected.

**D3 — Server-retained / replayed history (REJECTED).** The device cannot decrypt
pre-join epochs (`max_past_epochs = 0`), and retaining history on the server
violates "the server is never history". Listed so the choice is on record.

**Targeting.** The bundle is addressed to the *one* joining device, not the whole
group, so the backfill is not fanned out to every device. (An MLS application
message reaches the whole group; a device-targeted control/application kind reaches
one queue. The latter is used; see Open Questions for the keying detail left to
the proto change.)

**Amount (user choice).** At link time the app asks "copy full history, or recent
only?". *Recent only* uses a `protocol/` window bound (e.g. last N messages per
conversation). *Full* is feasible because the payload is text-only: even ~100k
messages is tens of MB; typical accounts are single-digit MB. A large transfer is
chunked under a `protocol/` max-bundle/chunk size and resumes per conversation.

**Media = references only.** The bundle carries each message's blob reference(s),
never bytes. The joining device fetches a referenced blob on demand like any
client. Because the server `blob_ttl` is 7 days and blobs are single-copy (purged
on delete, blob-store), a reference to media older than the TTL (or deleted) no
longer resolves: the joiner shows "media unavailable". Text is complete; old media
is best-effort. This is the owner-accepted trade for not shipping media bytes.

```mermaid
flowchart TD
    J[Device of U joins group G: fresh link or re-add] --> H{Local history for G?}
    H -->|yes| D[Done]
    H -->|no| R[Joiner sends history request G + chosen bound]
    R --> S{Another device of U online?}
    S -->|no| F[Complete join + floor notice; retry when a source connects]
    S -->|yes| B[Source encrypts bounded bundle text + blob refs to joiner]
    B --> Q[Server queues bundle to joiner's queue only - ciphertext]
    Q --> M[Joiner decrypts, de-dups by server_seq, merges]
    M --> V[Old-media refs that have expired show 'media unavailable']
```

## Risks / Trade-offs

- **Needs an online source device.** → Tie the request to the new-device-add
  moment (adding device is online) and fall back to the floor; never block the
  join. Retry when a source next connects.
- **Full-history transfer size.** → Text-only keeps it small; chunk under a
  `protocol/` cap and resume per conversation.
- **Old media unavailable.** → Owner-accepted (references only). The app renders a
  clear "media unavailable" placeholder, distinct from a still-loading blob.
- **Duplicate vs live messages.** → Merge is by `server_seq`; the joiner de-dups
  against anything it already received live during/after the join.
- **Trust.** → The source is another device of the *same user*, already in the
  group; the bundle is encrypted to the joiner's device key. A compromised source
  device is already in the group and gains nothing here.

## Open Questions

- **Exact keying of the device-targeted bundle** (encrypt-to-device via a pairwise
  secret derived from the shared group, vs a dedicated 1:1 MLS channel between the
  two devices). Settled in the proto-first step; both preserve server-blindness.
- **Request discovery** — does the joiner broadcast one request the first online
  source answers, or does the adding device push proactively right after Add?
  Resolve in the proto step; proactive push from the adding device is the simplest
  (it is online by construction at link time).
