## ADDED Requirements

### Requirement: Saved sticker store
The core SHALL own a device-local saved-sticker store and SHALL send a saved sticker
without re-encoding it. The store SHALL hold each saved sticker as its core-encoded
transparent WebP (within `MAX_IMAGE_BYTES`) with `width`, `height`, ThumbHash, a
content hash and an added-at time, in device-local SQLite outside the MLS group state
and never uploaded, offering save (copying the bytes in), list, delete and reorder,
with content-hash dedup and the `protocol/` library cap. `send_saved_sticker` SHALL
take the stored bytes straight into the existing image blob crypto, upload-then-
`APPLICATION` send order, cache, ack-delete, expiry and resend as an `Image` body,
running no cutout and no WebP encode. Keys never leave the core and the image encode
pipeline is unchanged. The core enforces this.

#### Scenario: Store round-trip
- **WHEN** the app saves an encoded cutout, lists the library, then deletes it
- **THEN** the core persists the WebP with its metadata in device-local SQLite, returns
  it in the list, and removes it on delete, never uploading it to the server

#### Scenario: Send skips the encode step
- **WHEN** the app calls `send_saved_sticker` for a stored sticker in a DM
- **THEN** the core sends the stored WebP as an `Image` body through the unchanged blob
  path without re-running the cutout or the WebP encode

#### Scenario: Keys and encode unchanged
- **WHEN** a saved sticker is stored and sent
- **THEN** the blob crypto and the image encode pipeline are the existing ones, and no
  key leaves the core
