# Tasks: message-padding

Owner approved padding (leaks L1 and L4) as the first privacy change on
2026-12-19, and accepted every design recommendation the same day (design.md:
Owner decisions). Client only; no server deploy.

## 1. Proto

- [x] 1.1 `proto/vyajena/v1/content.proto`: add `uint64 media_size` to `Image`
  (9), `Audio` (7) and `Video` (10), each commented: the real media length
  inside a padded blob, 0 for an unpadded one (message-padding: Blobs are
  padded to size buckets). Update the `blob_size` comments: the padded total.
- [x] 1.2 `cargo run -p pbgen`; commit the three regenerated `pb.rs` files with
  the proto. `buf lint` and `buf breaking --against '.git#branch=main'` clean.

## 2. Spikes

- [x] 2.1 S1 in `spikes/padding/` (design.md: Spikes): per-message
  `set_configuration(padding_size = bucket)` gives a `PrivateMessage.ciphertext`
  of exactly the bucket for every `Content` length up to `MAX_CONTENT_BYTES`,
  a constant envelope size per bucket, all under 65,536; reload from storage
  still decrypts. Record the result under D2, delete the spike.
- [x] 2.2 S2: an own-leaf update commit with `leaf_node_parameters` carrying
  `capabilities()` plus `0xF0A7` is accepted by a test server and other members
  see the new capabilities. Record the result under D8, delete the spike.

## 3. protocol/ rules (fast tests, no server)

- [x] 3.1 `protocol/src/message_padding.rs`: `APPLICATION_BUCKETS`,
  `APPLICATION_TOP_BUCKET` (`MAX_APPLICATION_CIPHERTEXT_BYTES - 512`),
  `application_bucket(content_len) -> Option<usize>`, `MIN_BLOB_BUCKET`,
  `blob_bucket(blob_len, cap) -> Option<u64>`, `PADDING_EXTENSION_TYPE = 0xF0A7`,
  `strip(plaintext, media_size) -> Result<&[u8], _>`, and the `media_size` body
  check. Export from `lib.rs`.
- [x] 3.2 `protocol/tests/protocol/message_padding.rs` (registered in
  `protocol.rs`):
  - `// spec: message-padding/padded-sizes-stay-within-the-server-s-limits`:
    the top bucket plus the largest MLS header fits 65,536; every
    `Content` length up to `MAX_CONTENT_BYTES` maps to a bucket; image, voice and
    video buckets never exceed their cap, and a blob at the cap stays at the cap.
  - `// spec: message-padding/blobs-are-padded-to-size-buckets`: the bucket
    sequence (64 KiB, 80, 96, 112, 128, 160 KiB …), the smallest bucket that
    holds `media + 40`, the cap clamp.
  - `// spec: message-padding/padded-blobs-are-stripped-and-checked`:
    `media_size` 0 keeps everything; non-zero tail refused; `media_size` over
    `blob_size - 40` refused.

## 4. Core: application message padding

- [x] 4.1 `client/src/messaging/mod.rs`: `MAX_CONTENT_BYTES =
  MAX_APPLICATION_CIPHERTEXT_BYTES - 1024`; fix its doc comment (padding now).
- [x] 4.2 `client/src/mls/group.rs`: `join_config()` and the group builders set
  `padding_size(256)`; a `join_config_padded(bucket)` for the send path.
- [x] 4.3 `client/src/engine/outbox.rs: encrypt`: compute
  `application_bucket(content.len())`, `set_configuration` with
  `join_config_padded(bucket)`, then `create_message`, all in the existing store
  transaction; on error the existing `reload_group_in` path restores the group.
- [x] 4.4 `client/tests/client/message_padding.rs` (fast where possible, through
  the public engine step/mls API):
  - `// spec: message-padding/application-messages-are-padded-to-buckets`: a
    short text and a 3×3 two-player move are 256; a 200- and a 380-character text
    are both 512; a group created with `padding_size` 0 pads on its next send;
    the largest board's moves stay in one bucket across a whole game (record the
    bucket per board in design.md D3).
  - `// spec: message-padding/padded-and-unpadded-messages-both-decrypt`: a
    receiver whose stored config has `padding_size` 0 decrypts padded messages,
    and a padding receiver decrypts unpadded ones; non-zero padding is refused.
    (Done: the non-zero-padding refusal is OpenMLS's own check, ValSem011; a
    test cannot forge padding inside the AEAD without OpenMLS internals, so it
    has no test of its own here.)
- [x] 4.5 One full-path test against the real test server
  (`// spec: message-padding/padded-sizes-stay-within-the-server-s-limits`): a
  `MAX_CONTENT_BYTES` text is accepted by the server and reaches Bob.

## 5. Core: capability marker and leaf refresh

- [x] 5.1 `client/src/mls/group.rs: capabilities()`: list
  `PADDING_EXTENSION_TYPE`; KeyPackages (`keys/mod.rs`) follow.
- [x] 5.2 `client/src/membership/mod.rs: stage`: own-leaf updates set
  `leaf_node_parameters` with `capabilities()`.
- [x] 5.3 Engine tick (`engine/step/tick.rs` rule, fast test): a group whose own
  leaf lacks `0xF0A7` is due for rotation on first start, with the usual jitter.
  Cover the lobby, DMs, named groups and the channels group.
- [x] 5.4 Tests:
  - `// spec: message-padding/the-own-leaf-lists-the-core-s-current-capabilities`:
    tick rule (fast); one full-path test that the server accepts the commit and
    Alice sees Bob's leaf list `0xF0A7`.
  - `// spec: message-padding/blob-padding-waits-for-every-member-s-app` (fast,
    on group state): one leaf without the marker → unpadded, `media_size` 0;
    all leaves with it → padded.

## 6. Core: blob padding

- [x] 6.1 `client/src/media/crypto.rs`: `encrypt` takes the target blob size and
  appends zeros before sealing; `decrypt` returns the plaintext for `strip`.
- [x] 6.2 `client/src/client.rs` (image, audio, video sends): decide the gate
  (5.4 rule), compute `blob_bucket` against `MAX_BLOB_BYTES` or the advertised
  video cap, set `blob_size` and `media_size` in the stored `Content`.
- [x] 6.3 `client/src/engine/uploads.rs`: pad to the stored `blob_size` so a
  retry is byte-identical.
- [x] 6.4 `client/src/messaging/mod.rs` (decode) and the three download paths
  in `client.rs`: check `media_size`, strip, cache only the media.
- [x] 6.5 Tests:
  - `// spec: message-padding/blobs-are-padded-to-size-buckets`: two voice
    messages of 5 s and 15 s upload 65,536-byte blobs; a retried upload is
    byte-identical (extend `blob_crypto.rs`/`images.rs` style).
  - `// spec: message-padding/padded-blobs-are-stripped-and-checked`: a padded
    picture opens to exactly `media_size` bytes and is cached stripped; an
    unpadded blob with no `media_size` plays whole.
  - `// spec: message-padding/padded-sizes-stay-within-the-server-s-limits`: a
    WebP within 40 bytes of 2 MiB pads to exactly `MAX_BLOB_BYTES` and `Blobs.UploadBlob` accepts
    it (one full-path test).

## 7. Docs and checks

- [x] 7.1 `docs/architecture-decisions.md`: in the metadata the server sees,
  application ciphertext and blob sizes are buckets (message-padding); the
  marker `0xF0A7`. No invariant changes.
- [x] 7.2 `cargo nextest run --workspace`, `cargo clippy --workspace
  --all-targets -- -D warnings`, `cargo fmt --check`, `buf lint`,
  `openspec validate message-padding --strict`.
- [ ] 7.3 Ship in an app release; no server deploy.
