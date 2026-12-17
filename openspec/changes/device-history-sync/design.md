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
- Copy the full text history on every join (owner, 2026-12-17).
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

## Build decisions (2026-12-07, owner approved building on HPKE)

These resolve the Open Questions above for the implementation.

**B1 — Confidentiality: HPKE-seal to a per-request ephemeral key the joiner puts
in its request (CHOSEN, revised 2026-12-07).** The joiner generates a fresh HPKE
keypair per request (`OpenMlsCrypto::derive_hpke_keypair` over
`CIPHERSUITE.hpke_config()`, the group's X25519/AES-128-GCM HPKE suite), keeps the
private key in memory keyed by `request_id`, and carries the public key in the
`HistoryRequest` (`recipient_hpke_key`). The source HPKE-seals the serialized
bundle to that public key and signs `(kem_output | ciphertext | request_id |
recipient_hpke_key | group_id)` with its device signature key; the joiner verifies
the signature against the source leaf's credential (same pinned-identity check as
every leaf, verify.rs), that the source is a device of the *same user* and a group
member, then opens with the stashed private key. Forward-secret (fresh keypair per
request); the private key never persists. Keys never leave the core.
  - *Why not seal to the joiner's MLS leaf encryption key (the first B1):* on
    OpenMLS 0.9.2 a device cannot read its own leaf encryption **private** key in
    a production build — `EncryptionKeyPair` is `pub(crate)` and the only public
    reader (`read_keys_from_key_store`) is gated behind the crate's `test-utils`
    feature. Pulling `test-utils` into the production core to reach a private key
    is unacceptable, so the leaf-key variant is out on this OpenMLS version. The
    ephemeral-key variant needs only the public `OpenMlsCrypto` HPKE API and is
    strictly simpler (no ratchet-tree lookup, no storage coupling).
  - *Distribution:* the public key rides in the request the joiner already sends,
    so there is no separate announcement, no new `Content` body, and nothing in
    the server key-directory. The source signs with its device key, so a relayed
    request cannot trick the source into sealing for an attacker (the joiner only
    opens a bundle whose `request_id` matches a keypair it generated).
  - *Rejected — pairwise key from the group exporter secret:* the MLS exporter
    secret is shared by every group member and the derivation context is public,
    so any other member could derive the same key. Confidential against the
    server but **not against the group**. Out.
  - *Rejected — dedicated 2-member MLS group:* correct but a whole group
    lifecycle (create, KeyPackage add, Welcome, commit log, teardown, hide it
    from the chat list, server membership tables) for a one-shot transfer. Too
    heavy.
  - *Rejected — new per-device backfill keypair:* clean but widens the change
    into device-identity/key-directory (new key lifecycle + public-key
    distribution). Unnecessary when the leaf key is already there and
    authenticated.
  - *Epoch rotation:* the source reads the leaf key when it answers; if the
    joiner's leaf rotates before it opens, the open fails and the joiner
    re-requests (bounded) — the same path as "no source online". Fine for a
    one-shot backfill taken right after join.

**B2 — Transport: a same-user device-targeted live relay (CHOSEN), not a new
durable queue.** Two new stream frames (not an overload of the MLS `Envelope`,
which is bound to group/epoch/MLS framing):
  - `HistoryRequest` (client -> server -> the requester's *own other connected*
    devices). Carries `group_id`, the bound, and a `request_id`. No content.
  - `HistoryBundle` (source -> server -> the *one* recipient device, same user).
    Carries the HPKE-sealed payload (opaque to the server) and chunk info.
  The server routes ciphertext between two currently-connected same-user devices
  and retains nothing ("routes ciphertext, never sees plaintext, delete once
  delivered"). It authorises both: a request fans out only to the sender's own
  other devices; a bundle is accepted only when `recipient` is another device of
  the sender's user. When the recipient is offline the bundle is simply not
  delivered and the joiner re-requests on its next connect (the spec's
  "retry when a source connects" / floor fallback). A durable per-device bundle
  queue (ack/TTL/sweep/cap) is deliberately **not** built in v1; noted as a
  hardening option if concurrent-online proves too weak in practice.

**B3 — Discovery: request/answer (CHOSEN over proactive push).** The joiner emits
a `HistoryRequest` on `JoinedGroup`/re-add with no local history, and re-emits on
each connect while it still lacks history. This single path satisfies all four
`device-history-sync` requirements (request, serve, no-block/floor, merge) and
unifies fresh-link and re-add. Proactive push from the adding device would still
need the request path for re-add and retry, so it is not added in v1.

**B4 — Bundle payload = decrypted `Content` + server metadata.** Each
`HistoryMessage` carries the source's locally-stored *decrypted* `Content` (which
already holds blob *references*, never bytes) plus `server_seq`, `sender`,
`msg_id`, `accepted_at`. The joiner merges/de-dups by `(sender, msg_id)` and
orders by `server_seq`, idempotent across chunks and re-delivery. `max_past_epochs
= 0` is irrelevant: the joiner never touches pre-join MLS ciphertext, only the
HPKE-sealed plaintext addressed to it.

**B5 — Floor signal needs a small core flag (corrects tasks.md "app-only").** The
app cannot today tell "member of a group with no earlier history" from "genuinely
empty new group" or the re-add "not kept" case. The core gains a per-chat
`history_floor` flag (set when this device joined an existing group via Welcome at
an epoch it did not create and holds no earlier messages; cleared when a backfill
populates earlier history), surfaced on the chat summary. So Task 1 carries a
minimal bridge/core change, done with the core tasks, not pure Dart.

## Implementation notes (2026-12-07, Rust core milestone)

What landed in the core, with the proto + protocol + server relay from the
proto-first step:

- **Transport (B2).** `server/src/messaging/stream.rs` relays `HistoryRequest` to
  the sender's own other connected devices and `HistoryBundle` to the one named
  recipient device, only when it is another device of the sender's user; it
  retains nothing. `requester`/`source` are server-set from the authenticated
  stream.
- **Core (B1/B4), `client/src/engine/history.rs`.** Source side seals a bounded
  window (`history_in`, clamped by `recent_limit`) into one or more
  `SealedBundle` chunks under `MAX_CHUNK_BYTES`, each HPKE-sealed to the request's
  ephemeral key and signed over
  `dhs::sealed_bundle_transcript(kem|ct|request_id|recipient_key|group_id)` with
  the device MLS signature key. Joiner side looks up the stashed per-request
  private key, checks the source is a same-user group member, verifies the
  signature against the source leaf credential, HPKE-opens, and merges via
  `insert_incoming_in` (idempotent by `server_seq` and `(sender_device, msg_id)`).
- **Floor + retry (B3/B5).** The `history_floor` flag is a `chat_history_floor`
  row (migration 0018), set on join with no local history and cleared when any
  valid bundle opens. On every connect the engine re-requests a backfill for each
  held group whose floor is still set, recreating the request after a restart
  (the ephemeral keypair is in memory only) — this is how "retry when a source
  next connects" survives a restart, not just an in-session link drop.
- **Request emission.** Sent from the lobby, DM and named-group join paths; a
  `HistoryRequest` carries the default recent window for now (the link-time
  full/recent choice, Task 5.1, is still owner-gated and app-side).

Covered by `client/tests/client/device_history_sync.rs` (two e2e tests: online
source serves + joiner merges, server stays blind; and join never blocks + retry
after an offline source reconnects across a restart).

**Still app-side (not in this milestone):** surfacing `history_floor` on the
bridge `ChatSummary` and the Dart floor notice (Task 1 UI), the link-time
full/recent choice (Task 5.1), and the unavailable-media placeholder (Task 5.2),
with their widget tests. These need the Flutter toolchain and the Task 5.1 UX
decision; they do not change the core wire contract above.

## Decisions (2026-12-17, owner)

A review of the built core found three gaps against the owner's goal of
seamless device-switching.

**B6 — Always full history (supersedes decision 2 and Task 5.1).** The joiner
always requests full history (`recent_limit = 0`) and the source sends every
stored chat message of the group, oldest chunk last, each chunk under
`MAX_CHUNK_BYTES`. `MAX_RECENT_WINDOW` no longer caps a full request; the source
pages through `history_in` rather than loading the whole chat at once. No
link-time screen. *Why:* text-only bundles are small, the floor covers the
offline case, and one less screen at link time.

**B7 — The bundle carries the source's read mark.** The read mark is a local id
(`chat_reads.read_up_to`), meaningless on another device, so the source sends it
as `HistoryPayload.read_up_to_seq`: the `server_seq` of the newest message at or
below its mark (0 if never read). The joiner advances its own mark, monotonically,
to its newest merged row with `server_seq <= read_up_to_seq`. Backfilled messages
the user already read on the source arrive read; later ones count by the one
unread rule (change `notification-fixes`), games included. *Why:* without it a
fresh device shows every backfilled message as unread. Additive proto field; an
older source sends 0 and nothing is marked read. The same `server_seq` form is
what `cross-device-read-state` sends, so the two agree.

**B8 — Backfilled game events replay into the game log.** The core today merges
backfilled rows with `insert_incoming_in` only. A live `GameEvent` also goes to
`record_game_event` (the `(chat, game_id)` fold); a backfilled one does not, so a
game started before the device joined shows a card with no board and its invite
can never be joined from that device, leaving the starter waiting. The merge
SHALL apply the same per-body side effects as the live path for game events
(record each event, by its `server_seq` and `accepted_at`). Deletes need nothing
extra: the source sends tombstoned rows as their `Delete` content. Profiles and
group settings are not chat rows and are not in the bundle; profiles already
reach a new device through the re-send after an Add.

Tasks 7.x carry B6–B8.

## Implementation notes (2026-12-17, B6–B8 and the app)

- **Full history (B6).** The joiner sends `recent_limit = 0`. The source walks
  the chat with `history_page_in` (pages of 500 by `server_seq`) and seals
  chunks under `MAX_CHUNK_BYTES`; no message count caps it. A non-zero limit
  from an older client is still clamped to `MAX_RECENT_WINDOW`.
  `DEFAULT_RECENT_WINDOW` is gone.
- **Read mark (B7).** Every chunk carries `read_up_to_seq` (the source's
  `read_mark_seq`). The joiner calls `mark_chat_read_through_seq`, which raises
  its mark, never lowers it, to the newest stored row at or below that
  sequence. Backfilled rows get new local ids above any live row the joiner
  already held. So a live row with a higher `server_seq` that arrived before
  the bundle can end up under the mark. This is rare, since the request goes
  out at join, and accepted. `cross-device-read-state` can reuse
  `read_mark_seq` and `mark_chat_read_through_seq` as they are.
- **Game events (B8).** The merge folds each backfilled `GameEvent` with
  `record_game_event`. It does this for duplicates too, since the call is
  idempotent by `(chat, game_id, server_seq)`.
- **Floor notice (Task 1).** `Chat.history_floor` / bridge
  `ChatSummary.history_floor`. `ChatModel` reads it on every `ChatsChanged` and
  shows a `HistoryFloorNotice` at the top of the chat.
- **Unavailable media (Task 5.2).** The existing expired-media placeholder
  already covers this. A backfilled reference whose blob is gone fails its
  download with `MediaExpired`, and the bubble shows the "Media expired" strip
  over the blur, never a spinner, with the caption kept. No new widget.
- **Channel posts.** Covered by B9 below (a follow-up to this milestone).

## Decision (2026-12-18): channel posts

**B9 — Channel posts travel in the channels group's backfill.** A channel is
an encrypted label inside the one channels group (change `channels`), and its
posts are stored under a per-channel chat id, not the group's own chat. The
backfill copied only `chat_of(group_id)`, so a new device saw every channel
empty. Now, for the channels group, the source walks the group's own chat and
then every channel chat it stores, each in `server_seq` order and chunked
under `MAX_CHUNK_BYTES` as before, and tags each channel post with
`HistoryMessage.channel_id` (16 bytes; empty for the group's own chat). Every
chunk carries `HistoryPayload.channel_reads`: one `ChannelReadMark` per
channel the source has read, in the B7 `server_seq` form. The joiner files a
tagged message under that channel through `ensure_channel`, the store path
the live receive uses, so a channel not yet in its directory is recorded
unnamed and named when the directory arrives. Game folding and de-duplication
are unchanged. It advances each channel's mark monotonically with
`mark_chat_read_through_seq`. Unjoined channels still never count.

- *Why the explicit tag and not the stored `Content.channel_id`:* a received
  post's stored content carries the id, but the source's own outgoing posts
  are stored without it (the outbox adds it when encrypting). The tag is how
  the source filed the post, which is what the joiner must reproduce.
- *Routing rule* (`protocol::device_history_sync::history_target`): an empty
  id is the group's own chat; a 16-byte id in the channels group is that
  channel. Anything else, a malformed id or a channel id in another group, is
  skipped and counted in the merge log, never filed in the wrong chat.
- *Trigger:* joining the channels group now emits `RequestHistory` like any
  named group (it emitted none, "it has no history"). Its own chat holds only
  the directory (`settings` rows), so a fresh device always requests it. A
  user with no other device gets no answer, the same bounded retry as the
  lobby. The floor flag is set on the hidden group chat, so no floor notice
  shows in a channel. That is acceptable for this follow-up.
- *Compatibility:* both fields are additive. An older source sends no tags and
  no channel marks, and behaviour is unchanged. An older joiner never requested
  the channels group.

Task 8 carries B9.
