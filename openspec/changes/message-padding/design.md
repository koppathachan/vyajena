## Context

The 2026-12-19 metadata review listed every leak the server, a copy of its
database or a federation peer sees. Two are about size:

- **L1, High:** an `APPLICATION` envelope's ciphertext is the exact `Content`
  plus a fixed MLS overhead. No group sets OpenMLS `padding_size`
  (`client/src/mls/group.rs`), and `MAX_CONTENT_BYTES` in
  `client/src/messaging/mod.rs` says so ("no padding"). A game move (a
  `GameEvent{move}` with a full `GameState` snapshot) has a stable size for a
  board and roster, a reaction or a short text is shorter, and a text's length is
  visible to the byte. proto3 drops zero fields, so `player_on_turn = 0` is two
  bytes shorter than any other turn.
- **L4, Medium:** a blob is `nonce(24) || AEAD(media) || tag(16)`
  (`client/src/media/crypto.rs`). Its size is the media's size plus 40, and the
  core re-encodes pictures (WebP q80) and videos (the fixed normalize target), so
  a known picture or clip sent twice gives the same size and can be matched.

What this change cannot hide, and leaves alone: the sender device, `server_seq`
and accept time (L2); the `silent` flag, which marks every game event and other
control traffic (L6); handshake sizes (commits and proposals are `PublicMessage`
and their content is public to the server); TLS record timing at the relay (L10).
Padding still helps L6 and L8: once sizes stop confirming the type, the silent
flag alone says "control traffic", not "a move on a 25×25 board".

Facts checked in the code before deciding (OpenMLS is pinned at `=0.9.2` and has
been since the first core commit, so every installed app has the same library):

- OpenMLS pads `PrivateMessageContent` so that
  `plaintext_len + aead_tag_len` is a multiple of `padding_size`
  (`framing/private_message.rs`, `encode_padded_ciphertext_content_detached`).
  The plaintext of an application message is `application_data` (a TLS varint
  length plus the bytes) and the Ed25519 signature (2 + 64 bytes; S1). With
  `padding_size = B` and `plaintext_len + 16 ≤ B`, the `PrivateMessage.ciphertext`
  field is exactly `B` bytes.
- A receiver strips RFC 9420 padding whatever its own `padding_size`, and
  rejects non-zero padding (`framing/codec.rs`, ValSem011). Receiving needs no
  configuration.
- `padding_size` lives in `MlsGroupJoinConfig`, stored per group in the sealed
  OpenMLS storage. `MlsGroup::set_configuration(storage, &config)` replaces and
  persists it; groups created before this change keep `padding_size = 0` until
  it is set.
- The server checks an `APPLICATION` envelope against
  `MAX_APPLICATION_CIPHERTEXT_BYTES` (65,536) and a blob against its configured
  `max_video_blob_bytes`, clamped to `[MAX_BLOB_BYTES, MAX_VIDEO_BYTES]`. It
  checks leaf capabilities only for the kind markers it requires
  (`server/src/membership/decision.rs: check_kind_extension`) and the admin-set
  marker; other listed extension types pass.
- An image's or voice message's receiver refuses `blob_size > MAX_BLOB_BYTES`;
  a video's receiver refuses `blob_size > MAX_VIDEO_BYTES`
  (`client/src/messaging/mod.rs`).

## Goals / Non-Goals

**Goals:** application ciphertext and blob sizes fall into a small set of
buckets; already-installed apps keep working throughout the rollout; no server
change or deploy; the cost stays small and is stated.

**Non-Goals:** cover traffic, timing obfuscation, hiding the sender (L2) or
membership (L3), padding handshakes, padding in transit beyond what the
envelope already is, changing the `silent` flag (L6).

## Decisions

### D1: Application messages use MLS padding, not a padding field in `Content`

Pad inside MLS with OpenMLS `padding_size`. It is RFC 9420's own mechanism,
covered by the AEAD and the signature, stripped by every installed receiver
(same OpenMLS version), and needs no proto change.

Rejected: a `bytes padding` field in `Content`. It would work too (old receivers
skip unknown fields), but the core would have to aim a protobuf length at a
target size around varint boundaries, and the padding would sit inside the
signed content for no gain.

### D2: Power-of-two buckets from 256 bytes, chosen per message

The encrypted content of every application message (the
`PrivateMessage.ciphertext` field, AEAD tag included) is one of:

```
256, 512, 1024, 2048, 4096, 8192, 16384, 32768, TOP = 65,024
```

`TOP` is `MAX_APPLICATION_CIPHERTEXT_BYTES - 512`. The core computes
`need = len(Content) + varint_len(len(Content)) + 66 + 16` (S1: the
signature's prefix is two bytes), picks the smallest
bucket `B ≥ need`, calls `set_configuration` with the group's usual join config
and `padding_size = B`, then `create_message`, in the same store transaction as
today (`engine/outbox.rs: encrypt`). The ciphertext field is then exactly `B`.
If `need` were ever off by a few bytes, OpenMLS rounds up to `2B`, the next
bucket for every `B < TOP`, and the tests below catch it.

The whole envelope the server sees is
`MlsMessage header + group_id(16) + epoch + content_type + empty AAD + encrypted
sender data + varint(B) + B`, a constant for a given bucket (group ids are all
16 bytes; the core sets no AAD). So the server sees at most nine sizes.

Why buckets and not the starting proposal of fixed 256-byte blocks:

| Scheme | Size classes up to 64 KiB | Worst overhead | Typical chat cost |
|---|---|---|---|
| none (today) | every byte | 0 | 0 |
| fixed 256 B blocks | 254 | +255 B | ≈ +128 B |
| power of two from 256 (chosen) | 9 | ×2 (only above 256) | ≈ +128 B below 256, more above |
| Padmé | ≈ 40 | +12 % | similar to blocks |

Most traffic is under 1 KiB, where blocks and buckets cost the same bytes, but
blocks still leak length in 256-byte steps (a 600- vs 900-byte text, a 5×5 vs
7×7 board). Above 1 KiB the doubling costs bytes on rare, long messages; those
are the ones whose length leaks most. The bandwidth is negligible next to one
picture.

### D3: How texts and game moves land

`need` for a text is about `len(text) + 20` (`sent_at`, the oneof tag and
lengths) plus 84–86. A game move is a `GameEvent{game_id, kind, move{edge, move_number,
snapshot: GameState}}` with the full board each time. `GameState` holds the
roster (`players`, each a `UserId` of about 20–30 bytes), `drawn_edges`
(`(r+1)c + r(c+1)` bits) and `box_owners` (`r·c` bytes): its size depends on
the board and roster only, varying by a few bytes over a game.

| Message | ≈ Content | need | Bucket |
|---|---|---|---|
| short text (≤ ~150 ASCII chars) | ≤ 172 | ≤ 256 | 256 |
| 3×3 board, 2 players, any move | ≈ 125 | ≈ 210 | 256 |
| text of ~150–400 chars | ≤ 428 | ≤ 512 | 512 |
| 5×5 board, 4 players | ≈ 200 | ≈ 290 | 512 |
| 10×10 board, 8 players | ≈ 405 | ≈ 490 | 512 |
| 25×25 board, 8 players (max) | ≈ 1,065 | ≈ 1,150 | 2048 |
| 1,000-char text | ≈ 1,020 | ≈ 1,105 | 2048 |

Measured (2026-12-19, test
`a_game_s_moves_stay_in_one_bucket_and_small_ones_look_like_short_texts`,
user ids of about 20 bytes): 3×3 with 2 players is 256, 5×5 with 4 players
and 10×10 with 8 players are 512, 25×25 with 8 players is 2048, for the first,
second, middle and last move alike.

So a small game's moves are the same size as short chat, and the largest board
looks like a long paragraph. Residual: a board whose `need` sits within a few
bytes of a bucket edge can cross it mid-game (for example when
`player_on_turn` becomes non-zero); that tells the server one bit about the
turn, which the silent flag and sender order (L2, L6) already reveal. Not worth
a game-specific rule.

### D4: Existing groups switch on the next send

No migration. Because the core sets `padding_size` before each
`create_message` (D2), a group created before the upgrade pads from its first
send after it. `join_config()` and the group builders also set
`padding_size = 256` so a freshly joined group's stored config is never 0.

### D5: Blobs are padded inside the AEAD, with `media_size` in `Content`

The plaintext of a padded blob is `media || zeros`; it is encrypted exactly as
today (same key, `blob_id` AAD, nonce derived from key and id, so a retried
upload stays byte-identical). `Image`, `Audio` and `Video` gain
`uint64 media_size` (fields 9, 7 and 10): the length of the real media inside
the blob, 0 for an unpadded blob. `blob_size` stays the blob's total size, so it
is now a bucket.

The receiver (enforced by the core): with `media_size = 0` it uses the whole
plaintext, as today; otherwise it requires
`media_size ≤ blob_size - 40` in the `Content` (else the message's body is
invalid, like any other malformed body) and, after decrypting, that every byte
after `media_size` is zero (else the blob counts as not decrypting,
`CryptoError::Invalid`), and keeps only the first `media_size` bytes. The media
cache holds the stripped media.

Rejected: padding outside the AEAD (an old receiver would fail to decrypt);
self-delimiting padding (`0x80 00…`) with no field (a receiver could not tell a
padded blob from an old sender's media that happens to end in those bytes).

### D6: Blob buckets are quarter steps between powers of two, at least 64 KiB

A blob's total size is the smallest of
`2^k · {1, 1.25, 1.5, 1.75}` (k ≥ 16, so 64 KiB, 80 KiB, 96 KiB, 112 KiB,
128 KiB, 160 KiB …) that holds `media + 40`, and never above the cap that
applies; when the next bucket is above the cap, the blob is padded to the cap
exactly. The caps are the ones the core enforces today: `MAX_BLOB_BYTES`
(2 MiB + 40) for pictures and voice messages, and the advertised
`max_video_blob_bytes` (`DEFAULT_MAX_VIDEO_BYTES` before the first connect)
for videos. So no padded blob is refused by an old receiver's
`blob_size` check or by the server's cap.

| Blob | Example media | Bucket | Overhead |
|---|---|---|---|
| 10 s voice | 30 KB | 64 KiB | +35 KB |
| 2 min voice (max) | 360 KB | 384 KiB | +33 KB |
| picture | 300 KB | 320 KiB | +28 KB |
| picture | 1.1 MB | 1.25 MiB | +210 KB |
| picture | 1.9 MB | 2 MiB | +197 KB |
| picture | 2 MiB − 20 B | cap (2 MiB + 40) | +60 B |
| 30 s video | 4.0 MB | 4 MiB, or cap | ≤ +200 KB |

Correction (implementation, 2026-12-19): the table first said a 1.9 MB
picture pads to the cap. By this rule it pads to the 2 MiB bucket; only a
WebP above 2 MiB − 40 bytes (whose blob is above 2 MiB) pads to the cap. The
spec's scenario "A large picture is padded to the cap, not past it" now names
such a WebP. The rule is unchanged.

Average overhead about 12 %, worst 25 % (just above a step). The blob store
quota (1 GiB, 7-day TTL) holds about 12 % fewer blobs at once; on the real
server's traffic that is far from the cap. Between 1 and 2 MiB there are four
picture sizes instead of a million. Rejected: plain powers of two (up to 100 %
more upload on mobile data); Padmé (≤ 12 % but about 30 classes per doubling at
these sizes, which keeps known-media matching plausible).

### D7: Blob padding waits for every member's app: marker `0xF0A7`

An old app would decrypt a padded blob to `media || zeros` and hand it to the
WebP decoder, the Ogg player or the platform video player. Trailing bytes are
likely harmless for WebP (RIFF length) and Ogg (resync), but not known for MP4,
and a picture that fails to open breaks "nothing is dropped silently". So:

- A padding-capable core lists `0xF0A7` (no data) in its leaf and KeyPackage
  capabilities, as `0xF0A6` gates admin sets.
- The sender pads a blob only when every leaf of the target group lists
  `0xF0A7` when the message is stored; otherwise it sends the blob unpadded,
  exactly as today. The decision is fixed in the stored `Content`
  (`blob_size`, `media_size`), so a resend or a delayed upload produces the same
  bytes.
- Application message padding (D1) needs no gate.

This is client-only: unlike co-admins (D14 there), no server record of
KeyPackage capabilities is needed, because the sender reads the leaves of its
own group state. A device that joins with an old app after the gate opened may
see one padded blob with trailing zeros; that window is accepted.

### D8: The own leaf re-lists the core's capabilities, once after the upgrade

A leaf keeps the capabilities of the KeyPackage it joined with until it is
replaced (co-admins D14), so an upgraded device's leaf would not list `0xF0A7`
until its next weekly own-leaf rotation, and only if that rotation sets the
capabilities, which the current `force_self_update` commit does not. So:

- Every own-leaf update commit the core makes sets the leaf's capabilities to
  `capabilities()` (OpenMLS `CommitBuilder::leaf_node_parameters`).
- On its first start, a core that lists `0xF0A7` treats its own leaf in every
  group whose leaf lacks it as due for rotation, with the usual jitter
  (`ROTATION_MAX_JITTER`), so the gate opens within about an hour of the last
  member updating and connecting, not a week.

An own-leaf update is a commit every member may make under the commit-authority
rule, so this changes no invariant. Its cost is one extra commit per group per
upgraded device, once.

```mermaid
flowchart TD
  S[User sends picture/voice/video] --> G{every leaf of the group<br/>lists 0xF0A7?}
  G -- no --> U[blob = media + 40 bytes<br/>media_size = 0]
  G -- yes --> P[pad media to bucket - 40<br/>media_size = real length<br/>blob_size = bucket]
  U --> Store[store Content + media, outbox]
  P --> Store
  Store --> Up[Blobs.UploadBlob<br/>same bytes on retry]
  Up --> M[Content padded by MLS to its bucket<br/>APPLICATION envelope]
  M --> R{receiver: media_size?}
  R -- 0 --> Old[use plaintext as is]
  R -- >0 --> Strip[check zeros after media_size<br/>keep first media_size bytes]
```

```mermaid
sequenceDiagram
  participant A as Alice's core (new)
  participant Srv as Server (unchanged)
  participant B as Bob's app (old)
  participant C as Carol's core (new)
  A->>A: need=210 → padding_size=256, create_message
  A->>Srv: APPLICATION (ciphertext field 256 B)
  Srv->>B: deliver
  Srv->>C: deliver
  B->>B: OpenMLS strips padding, decodes Content
  C->>C: same
  Note over A,C: blob gate closed while Bob's leaf lacks 0xF0A7
  B-->>B: Bob updates the app
  B->>Srv: own-leaf update commit, capabilities with 0xF0A7
  Note over A,C: gate opens: Alice's next picture is padded
```

### D9: `protocol/` holds the rules; `MAX_CONTENT_BYTES` drops by 512

New module `protocol::message_padding` (one module per spec capability):
`APPLICATION_BUCKETS`, `application_bucket(content_len) -> Option<usize>`,
`MIN_BLOB_BUCKET`, `blob_bucket(blob_len, cap) -> Option<u64>`,
`PADDING_EXTENSION_TYPE = 0xF0A7`, and `strip(plaintext, media_size)`. All are
pure and get fast tests in `protocol/tests/message_padding.rs`.

`MAX_CONTENT_BYTES` becomes `MAX_APPLICATION_CIPHERTEXT_BYTES - 1024`
(64,512 bytes): with the varint and signature, `need ≤ 64,597 ≤ TOP`, and the
whole envelope stays under 65,536. A text is limited "to what encrypts within
the cap" (`message-content: Text only`); the limit moves by 512 bytes, which no
one will notice.

### D10: Rollout and compatibility

| Sender → receiver | Application message | Blob |
|---|---|---|
| new → old app | padded; old OpenMLS strips it | unpadded until every leaf lists `0xF0A7` |
| old app → new | unpadded; decrypts as today | `media_size` absent → used as is |
| new → new | padded | padded once the gate is open |
| new → server | sizes are buckets, all under the caps | bucket ≤ configured cap |

A receiver never requires padding (it cannot be enforced during a rollout and
proves nothing: a modified client can always send unpadded). The server is not
told about padding and does not change; `server/src/pb.rs` is regenerated for
the new `Content` fields because `pbgen` writes all three files, but the server
never decodes `Content`, so no deploy is needed.

## Spikes

- **S1 (before the outbox code):** in a throwaway `spikes/padding/`, encrypt
  `Content`s of every length from 0 to `MAX_CONTENT_BYTES` (stepping near each
  bucket edge) with `set_configuration(padding_size = application_bucket(n))`
  and check the `PrivateMessage.ciphertext` length equals the bucket, the whole
  envelope is constant per bucket and under 65,536, and a group reloaded from
  storage keeps decrypting both ways. Result (2026-12-19, run as the tests
  `every_content_length_encrypts_to_exactly_its_bucket` and
  `padded_and_unpadded_messages_both_decrypt_after_reload` in
  `client/tests/client/message_padding.rs`, kept): confirmed once the
  signature's length prefix is counted as two bytes (64 is above the one-byte
  varint range), so `need = len(Content) + varint_len(len(Content)) + 66 + 16`,
  one byte more than D2 first said; `APPLICATION_SIGNATURE_BYTES` is `2 + 64`.
  For every length from 0 to `MAX_CONTENT_BYTES` (each bucket edge and its
  neighbours) the envelope is the bucket, its varint and a constant 60 bytes;
  the largest is 65,088 bytes, under 65,536. A receiver whose stored config has
  `padding_size` 0 decrypts padded messages, a padding sender decrypts
  unpadded ones, and a reloaded group keeps its padding. A short text (up to
  about 150 ASCII characters) and a 3×3 two-player move are 256; 200- and
  380-character texts are both 512 (full-path test
  `texts_and_the_largest_text_go_out_padded_to_their_buckets`).
- **S2 (before the gate code):** commit an own-leaf update with
  `leaf_node_parameters` carrying `capabilities()` plus `0xF0A7` against a real
  test server; check the server accepts it and other members see the new
  capabilities. Result (2026-12-19, run as the test
  `own_leaf_updates_list_the_marker_and_open_the_blob_gate` and the existing
  rotation tests against a real test server, kept): confirmed. A
  `force_self_update` commit with `leaf_node_parameters` carrying
  `capabilities()` replaces a leaf that lacked `0xF0A7` with one that lists it;
  the other member sees it after merging, and the blob gate opens once both
  leaves list it. The server accepts every rotation commit and every
  KeyPackage listing `0xF0A7` (its capability checks look only for the markers
  it requires). The params are set only on commits that force a path, so add
  and remove commits stay as they were. A DM or named group whose own leaf
  lacks the marker rotates at the next upkeep check like a due weekly rotation
  (no jitter, as for every DM rotation today); the lobby waits its usual
  jitter.

Found while implementing (2026-12-19): the core's `Blobs` client decoded at
most gRPC's default 4 MiB, so a video blob of 4 MiB or more could be uploaded
but not downloaded. Padding makes this common (every video between 3.5 and
4 MiB pads to the 4 MiB bucket), so the client now decodes downloads up to
`protocol::video::max_upload_request_bytes(MAX_VIDEO_BYTES)`; the full-path
test `a_video_above_the_last_bucket_pads_to_the_cap_and_is_accepted` covers a
4.5 MB clip padded to a 5,000,000-byte cap.

## Risks / Trade-offs

- [The `need` formula drifts from OpenMLS's encoding after an upgrade] → the
  exact-size test (`application-messages-are-padded-to-buckets`) fails loudly;
  the fallback is still a multiple of a bucket.
- [`set_configuration` writes the join config on every send] → one small row
  write inside a transaction the send already opens.
- [One old device in the lobby keeps blob padding off for the whole lobby] →
  intended (owner, 2026-12-19); the owner can raise `min_app_version` to push
  stragglers.
- [Trailing zeros reach an old app that joins after the gate opened] → rare
  window; WebP and Ogg tolerate it; documented.
- [12 % more blob bytes on mobile data and in the quota] → stated above.

## Migration Plan

Client release only. Order: proto + `pbgen`, `protocol/` rules, core, app
release. No server deploy. Rollback: an older app still reads everything a newer
one sent (padded MLS is standard; padded blobs only flow once every leaf lists
`0xF0A7`, and a downgraded device's next leaf rotation drops the marker).

## Owner decisions (accepted 2026-12-19: "Accept all recs")

1. **Application buckets:** powers of two from 256 B (D2), not fixed 256-byte
   blocks.
2. **Blob buckets:** quarter steps between powers of two, minimum 64 KiB (D6).
3. **Blob gate:** pad a blob only when every leaf of the group lists `0xF0A7`
   (D7). The owner judges old-app trailing zeros a non-risk with fewer than 20
   phones; the gate stays anyway as the safe default.
4. **Upgrade-time leaf rotation:** re-list capabilities right after the upgrade,
   one extra commit per group per device (D8).

No open decisions remain.
