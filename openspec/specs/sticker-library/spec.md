# sticker-library Specification

## Purpose
TBD - created by archiving change sticker-library. Update Purpose after archive.
## Requirements
### Requirement: Saved sticker library
The core SHALL keep a device-local store of saved stickers — each the core-encoded
transparent WebP (within `MAX_IMAGE_BYTES`) with its `width`, `height`, ThumbHash, a
content hash and an added-at time — that the app can list (as id plus thumbnail
metadata), reorder and delete, deduplicated by content hash and bounded by the
`protocol/` library cap. The store SHALL live outside the MLS group state, at rest
like the decrypted media cache, and SHALL be owned by the core: Dart holds no
sticker bytes beyond what it shows and asks the core to save, list, send and delete.
The client enforces this.

#### Scenario: Save, list and delete
- **WHEN** Alice saves two cutouts, lists her stickers, then deletes one
- **THEN** the core stores both encoded WebP stickers, returns both to the list with
  their ids and thumbnails, and after the delete returns only the remaining one

#### Scenario: Saving the same sticker twice is deduped
- **WHEN** Alice saves a sticker whose bytes are already in the library
- **THEN** the core returns the existing sticker's id and does not add a duplicate

#### Scenario: The library is full
- **WHEN** Alice saves a sticker that would exceed the `protocol/` library cap
- **THEN** the core refuses the save and reports the library is full so the app can
  tell her, and the existing stickers are unchanged

### Requirement: A saved sticker is still an ordinary image
A saved or re-sent sticker SHALL be an ordinary transparent `Image` body on the wire
with no new `Content` body, no new RPC and no proto change, and re-sending a saved
sticker SHALL NOT re-run the cutout or the WebP encode: the stored bytes go straight
into the existing image blob crypto, upload-then-`APPLICATION` send order, cache,
ack-delete, expiry and resend. A client that knows nothing of the library SHALL
render a re-sent sticker as a normal transparent image. The client enforces this.

#### Scenario: Re-send reuses the stored bytes
- **WHEN** Bob taps a saved sticker in the tray to send it to a DM
- **THEN** the core sends the stored WebP as an `Image` body through the unchanged
  blob path, encoding nothing again, and Bob's message shows as sending until accepted

#### Scenario: An old client sees a normal image
- **WHEN** a re-sent sticker reaches a client with no sticker-library feature
- **THEN** it renders as an ordinary transparent image, since the wire carries only an
  `Image` body

### Requirement: The library stays on the device
The sticker library SHALL stay on the device: the core SHALL NOT upload it to the
server or sync it to the user's other devices, so a newly linked device starts with
an empty library, and a sticker SHALL leave the device only by a user action — sending
it into a conversation (an ordinary `Image`), or, in a future change, exporting it
through the OS. Saving a
received sticker SHALL copy its bytes into the library so the saved copy survives the
source message's expiry or deletion, with the privacy consequence that a sender cannot
withdraw a copy a receiver has already saved. The client enforces this.

#### Scenario: A new device has no stickers
- **WHEN** Alice links a new device and opens the sticker tray
- **THEN** the library is empty, because the core never synced it from her other device

#### Scenario: A saved sticker outlives the message
- **WHEN** Bob saves a sticker Alice sent and Alice's original message later expires or
  is deleted
- **THEN** Bob's saved copy remains in his library, independent of the source message

