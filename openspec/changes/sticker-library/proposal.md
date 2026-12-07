## Why

Today a sticker is **create-and-send only**: the `photo-sticker` flow cuts a
subject out of a freshly picked photo and sends it once, and it is gone. There is
no way to keep a sticker, send it again, tidy the ones you have, or bring one in
from (or send one out to) the rest of the phone. The owner wants a **personal
sticker library** (owner, 2026-12-07): save a cutout once and reuse it, manage the
collection, and import/export single stickers — so stickers become a thing you
build up and reach for, not a one-shot.

A sticker is still an ordinary transparent `Image` (the `photo-sticker` decision),
so this is an **app + core** change with **no wire change and no server
component** — the library lives on the device, and sending a saved sticker reuses
the existing image blob path.

## What Changes

- **A device-local sticker library in the core.** The core keeps a small on-device
  store of saved stickers — each the already-core-encoded transparent WebP plus its
  `width`/`height`, ThumbHash, a content hash for dedup and an added-at time. It is
  device-local like the media cache (plaintext at rest, same posture as other
  decrypted media on the device), **never uploaded, never synced to the server or
  to the user's other devices** in this MVP. The core still owns the bytes; Dart
  only shows thumbnails and asks the core to save/send/delete.
- **Save.** A cutout can be added to the library from the `photo-sticker` preview
  ("Add to my stickers"), and a received sticker/image can be saved from the chat
  (long-press → "Save to my stickers"). Saving **copies** the encoded bytes into the
  library, so a saved sticker survives the original message's expiry or deletion.
- **Reuse.** The composer gains a **sticker tray** (a Stickers entry in the
  attachment sheet) listing saved stickers; tapping one sends it into the current
  conversation through the **unchanged image blob/send order, with no re-cutout and
  no re-encode** — the stored WebP is already a valid sticker image. Offered
  wherever images are (the lobby, named groups and DMs).
- **Manage.** A management screen lists the saved stickers (most-recent first),
  with delete and reorder.
- **Import / export (single stickers).** Import an image from the phone (the OS
  photo/file picker) into the library — optionally run through the same on-device
  cutout; export/share a saved sticker out through the **OS share sheet** (and
  save-to-Photos). Both are user-initiated and go through the platform, never the
  wire.
- **No proto, server or core-crypto change.** A saved sticker reuses the existing
  `Image` body and `Blobs` RPCs; the only new core surface is the device-local
  store and a "send an already-encoded sticker" entry that skips the encode step.
  Keys and the encode pipeline stay in the core (invariant: the core owns every
  media transform). `buf lint`/`buf breaking`: nothing to change.
- Details and decisions: `design.md`.

## Open decisions resolved (owner, 2026-12-07)

- **Transport:** a saved/sent sticker is an ordinary transparent `Image`; **no proto
  change**, no new `Content` body, no `is_sticker` wire hint (that stays
  `photo-sticker`'s deferred future work). Old clients see a normal image.
- **Where it lives:** **device-local in the core**, like the media cache; no server
  component.
- **Reuse cost:** sending a saved sticker **does not re-cut or re-encode**; the
  stored WebP goes straight through the existing blob/send path.

## Open decisions for the owner (NOT decided here — policy)

- **OD1 — Multi-device sync of the library.** MVP proposal: **device-local only, no
  sync** (a new device starts with an empty library), consistent with the existing
  new-device backfill gaps. A future `e2ee-history-sync`-style path could carry it.
- **OD2 — Sticker packs.** MVP proposal: **single stickers only**; importing,
  sharing or installing a *bundled pack* (à la Telegram/WhatsApp) is out of MVP.
- **OD3 — What may be saved.** MVP proposal: **any image you created or received**
  may be saved as a sticker (it may be opaque if it was never cut out), not only
  transparent cutouts — the library doubles as a reusable-image shelf. Restricting
  to transparent-only is the alternative.
- **OD4 — Library cap.** MVP proposal: a **count and total-bytes cap** defined in
  `protocol/` (e.g. 200 stickers), surfaced to the user when full. Exact numbers to
  the owner.

## Proto files touched

- **None.** A saved sticker reuses the existing `Image` body and the `Blobs` RPCs;
  `protocol/`: reuse `MAX_IMAGE_EDGE`, `MAX_IMAGE_BYTES`, `WEBP_QUALITY`,
  `MAX_THUMBHASH_BYTES`, `BLOB_*` and the `protocol::photo_sticker` RGBA contract
  as-is, and add only the library-cap constants (OD4) — no wire constants.

## Capabilities

### New Capabilities

- `sticker-library`: a device-local store of saved stickers, saving a sticker into
  it, reusing one without re-encoding, and importing/exporting single stickers — all
  on the device, a sticker staying an ordinary transparent `Image`.

### Modified Capabilities

- `app-ui`: save a sticker (from the cutout preview and from a received image), a
  composer **sticker tray** to send a saved one, a **manage-your-stickers** screen,
  and **import/export** a single sticker through the OS.
- `client-runtime`: a device-local **saved-sticker store** in the core, and sending
  a saved sticker through the unchanged blob/send order **without re-encoding**; the
  encode pipeline and blob crypto are unchanged and keys stay in the core.
