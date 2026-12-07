# Design — sticker-library

Build a personal sticker library on top of the shipped `photo-sticker` cutout, as
an **app + core** change with **no wire change**. A saved/sent sticker stays an
ordinary transparent `Image`, so everything the server, relay and other clients do
is unchanged; the only new machinery is a device-local store in the core and the UI
around it.

## D1. The library lives in the core, device-local, like the media cache

The core already encodes the sticker WebP and owns the blob bytes (invariant: the
core owns every media transform). The library is therefore a **core-owned
device-local store**, not an app-side one: a SQLite table holding, per sticker, the
core-encoded transparent WebP bytes (≤ `MAX_IMAGE_BYTES`, so small), `width`,
`height`, the ThumbHash, a `content_hash` for dedup, and `added_at`. It sits at rest
exactly like the decrypted media cache — plaintext on the device, outside the MLS
group state, never sealed as group state and never uploaded. Dart holds no sticker
bytes beyond what it shows; it calls the core to save, list (thumbnail + id), send
and delete.

*Alternative rejected:* an app-side (Dart) store. It would duplicate the core's
image handling per platform, put decrypted media bytes under Dart's ownership
against the "Dart never stores content" spirit, and not be exercised by the core's
Rust tests.

## D2. Reuse sends the stored sticker **without re-encoding**

A saved sticker is already a valid, core-encoded sticker `Image`. Sending it again
MUST NOT re-run the cutout or the WebP encode: the core adds a
`send_saved_sticker(sticker_id, conversation)` entry that takes the stored bytes
straight into the **existing** image blob crypto, upload-then-`APPLICATION` send
order, cache, ack-delete, expiry and resend. It is an `Image` body on the wire, the
same as a freshly made sticker — **no new RPC, no proto change**.

*Alternative rejected:* store the straight-alpha RGBA cutout and re-encode on every
send. RGBA is large (bloats the store) and re-encoding is wasted work for bytes the
core already produced.

## D3. Save = copy the encoded bytes into the store

- From the **cutout preview** (`photo-sticker`): the core already holds the just-
  encoded WebP for the send; "Add to my stickers" copies those bytes into the store.
- From a **received image**: the bytes are already downloaded into the media cache;
  "Save to my stickers" copies them into the store. Because it is a **copy**, a saved
  sticker is independent of the source message — it survives the message's 7-day
  expiry or a later delete (a privacy consequence stated in the spec: a sender
  cannot un-send a copy the receiver has saved, exactly as with any saved media).

Dedup by `content_hash`: saving bytes already in the store is a no-op that returns
the existing id (so re-saving the same sticker does not pile up duplicates, OD3).

## D4. Import / export go through the OS, never the wire

- **Import:** the OS photo/file picker yields an image; it enters the library either
  as-is (OD3) or through the same on-device `SegmentationSource` cutout, then D3's
  save. No server, no wire.
- **Export:** **deferred to a future change (owner, 2026-12-07).** The plan was to
  hand a saved sticker's bytes to the **OS share sheet** (and save-to-Photos) — the
  platform owns where it goes; the app shares a file, never a message. That needs a new
  `share_plus` platform dependency (a new supply-chain surface), so rather than add a
  dependency for a share-out nicety, the owner chose to **ship this change import-only**
  and revisit export (with `share_plus`) separately. Nothing on the wire changes either
  way. (A sticker shared *into a vyajena conversation* is just D2 (send), which ships.)

## D5. The seam and the fake, mirroring the existing scopes

A `StickerLibrary` abstraction offered by a `StickerLibraryScope` inherited widget
(mirroring `PicturePickerScope`/`VideoScope`/`SegmenterScope`): `list()`, `image(id)`,
`saveCutout(cutout)`, `saveReceived(messageId)`, `saveImported(bytes)`,
`send(id, {chatId})`, `delete(id)`, `reorder(ids)`. Import is these save methods fed by
the OS picker (and, optionally, the on-device cutout) from the manage screen — not a
seam method of its own; export has no seam method, since it is deferred (D4). The real
`CoreStickerLibrary` maps the core's `SavedStickerView` to the domain `SavedSticker`
and the core's save errors to `StickerSaveException`. A `FakeStickerLibrary` in
`app/test/support/` holds an in-memory list so no widget test touches the core or the
OS. The composer, the manage screen and the save affordances read
`StickerLibraryScope.of(context)` and never call the bridge directly — the
capture/send flow does not bypass the seam.

## D6. No proto, server or core-crypto change

Reuses the `Image` body, the `Blobs` RPCs, `protocol::photo_sticker`'s RGBA
contract and all image/blob limits. The only `protocol/` addition is the library-cap
constants (OD4). `buf lint`/`buf breaking` have nothing to check; the server, relay
and old clients are untouched.

## D7. Device-local, no multi-device sync (MVP — OD1)

The library does not sync across a user's devices in this MVP: a newly linked device
starts empty. This matches the existing new-device backfill gaps; a future
history-sync-style change can carry the library behind the same store. Stated so the
spec does not promise sync.

## Flow

```mermaid
flowchart TD
  cut["photo-sticker cutout (RGBA)"] -->|core encodes WebP| enc["encoded sticker WebP (core)"]
  recv["received image (media cache)"] -->|copy bytes| store
  enc -->|Add to my stickers| store[("sticker library\n(core, device-local SQLite)")]
  imp["OS photo/file picker"] -->|import, optional cutout| store
  store -->|tray: tap a sticker| send["send_saved_sticker\n(no re-encode)"]
  send -->|existing Image blob path| wire["Image body → relay → server"]
  store -. "export (deferred: needs share_plus)" .-> os["OS share sheet / Photos"]
  store -->|manage| mng["list · delete · reorder"]
```

## Spikes (at implementation time — not planning)

- **S1 — send-without-re-encode + dedup:** confirm the core can take stored sticker
  bytes straight into the blob/send order (no encode step) and that the receiver
  renders them identically to a freshly made sticker, and that `content_hash` dedup
  catches a re-save of the same cutout. Record the result and the chosen
  `content_hash` (e.g. BLAKE3 of the encoded bytes) here. Verified by
  `client/tests/sticker_library.rs`.

  **Result (done):** confirmed. `Client::send_saved_sticker` re-wraps the stored
  `EncodedImage` (webp, width, height, thumbhash) and calls the existing private
  `queue_encoded` — the same function the fresh-cutout path ends in — so there is no
  second encode or re-cutout, only a fresh `blob_id`/key; the receiver downloads a
  byte-identical transparent WebP (`save_a_cutout_then_reuse_it_as_an_ordinary_image`
  asserts `server.blobs().len() == 1` and transparency on the received image).
  `content_hash` is **SHA-256 of the encoded WebP bytes** (not BLAKE3 — `sha2` is
  already a dependency of `client` and `protocol`, so no new crate), stored `UNIQUE`;
  a re-save of the same cutout returns the existing id with no new row
  (`save ... again` asserts the same id and one row). Verified by
  `client/tests/client/sticker_library.rs` (3 tests) and
  `bridge/tests/bridge/sticker_library.rs` (1 test).
