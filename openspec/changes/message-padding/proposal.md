## Why

Every ciphertext the server stores has its exact size. The core sets no MLS
`padding_size` (`client/src/mls/group.rs`, `client/src/messaging/mod.rs`), and a
blob is the media plus a fixed 40 bytes (`protocol::video::blob_size`). That
size tells the server, a federation peer or anyone holding a copy of its database what kind of
message went past: a game move has a stable size for a board size and player
count, a reaction is shorter than a sentence, a text's length is visible to the
byte, and a re-encoded known picture or video can be matched by its exact size.
The 2026-12-19 metadata review ranked this leak L1 (application messages, High)
and L4 (blobs, Medium); it is the cheapest of the high-severity leaks to fix. The
owner approved padding as the first privacy change on 2026-12-19.

## What Changes

- **Core, application messages:** every `APPLICATION` envelope the core sends is
  padded inside MLS (RFC 9420 `PrivateMessageContent` padding) so its encrypted
  content is one of a fixed set of sizes: 256 bytes doubling up to 32 KiB, and
  one top bucket just under the ciphertext cap. The core picks the bucket per
  message and sets the group's OpenMLS `padding_size` to it before encrypting.
  Commits and proposals stay `PublicMessage` and unpadded (they are public to the
  server anyway).
- **Core, blobs:** pictures, voice messages and videos are padded with zero bytes
  inside the blob's AEAD to one of a set of size buckets (quarter steps between
  powers of two, at least 64 KiB, never above the cap that applies). A new
  encrypted field gives the real media length so the receiver strips the padding.
- **Rollout:** padded MLS messages need nothing new from receivers: every OpenMLS
  version the app has shipped strips RFC 9420 padding. Padded blobs would show
  trailing zeros to an old app, so a sender pads a blob only when every leaf of
  the group lists a new capability marker `0xF0A7`; the core re-lists its
  capabilities in its own leaf once after the upgrade, so the gate opens when the
  last device of a group updates.
- **`protocol/`:** a new module `message_padding` holds the bucket rules and
  constants; `MAX_CONTENT_BYTES` drops by 512 bytes so the largest message still
  fits the top bucket under the 65,536-byte cap.
- **Server:** no behaviour change and no deploy. Its size checks
  (`MAX_APPLICATION_CIPHERTEXT_BYTES`, the configured blob cap, the blob store
  quota) hold for every padded size; `server/src/pb.rs` is regenerated for the
  new `Content` fields, which the server never decodes.

## Capabilities

### New Capabilities
- `message-padding`: padding of application ciphertext and of blobs to size
  buckets, the capability marker that gates blob padding, and how padded and
  unpadded traffic mix during the rollout.

### Modified Capabilities
None. `message-content: Text only`, `wire-transport: Size limits`,
`blob-store: Upload` and `client-runtime: Blob crypto and send order` keep their
text; this change adds rules on top of them in `message-padding`.

## Open decisions resolved

- Leak L1 (exact application ciphertext size) and L4 (exact blob size) from the
  2026-12-19 metadata review: padded, client only.
- Owner accepted every recommendation on 2026-12-19 ("Accept all recs"):
  power-of-two application buckets from 256 B (D2), quarter-step blob buckets
  from 64 KiB (D6), blob padding gated on every leaf listing `0xF0A7` (D7), and
  re-listing capabilities right after the upgrade (D8). No open decisions remain.

## Impact

- **Proto:** `proto/vyajena/v1/content.proto` gains `media_size` on `Image` (9),
  `Audio` (7) and `Video` (10). Additive; old apps ignore it. Regenerate with
  `cargo run -p pbgen`.
- **protocol/:** new `message_padding.rs` (buckets, marker `0xF0A7`), tests in
  `protocol/tests/message_padding.rs`.
- **client/:** `mls/group.rs` (padding config, capabilities), `engine/outbox.rs`
  (bucket per message), `messaging/mod.rs` (`MAX_CONTENT_BYTES`, `media_size`
  checks), `media/crypto.rs` (pad and strip), `engine/uploads.rs`, `client.rs`
  (blob sizes, download strip), `membership/` (own leaf update re-lists
  capabilities).
- **bridge/, app/:** none.
- **server/:** regenerated `pb.rs` only; no deploy needed.
- **Cost:** a few hundred bytes more per chat message and up to 25% more per blob
  (about 12% on average); numbers in `design.md`.
