## ADDED Requirements

### Requirement: Video sticker is an animated image
A video sticker SHALL be sent as an ordinary `Image` body (photo-sticker: Sticker is an
image) whose WebP is animated and loops without end, with no sound, no new `Content` body,
no new RPC and no proto change. Its corners SHALL be transparent, so every client draws it
as a sticker. It SHALL ride the existing image blob path unchanged, and a client that knows
nothing of video stickers SHALL show it as a picture, never as an error. The client
enforces this.

#### Scenario: Alice sends a video sticker
- **WHEN** Alice sends a video sticker in a DM with Bob
- **THEN** her core sends one `Content` with an `Image` body that references an animated
  WebP with transparent corners, and no key outside the ciphertext

#### Scenario: Bob's app is older
- **WHEN** Bob's app has no video sticker feature
- **THEN** he receives it as a transparent picture through the normal image bubble and
  nothing fails

### Requirement: Video sticker limits
A video sticker SHALL be at most 3 000 ms, 12 frames a second, 320 px on a side and 512 KB,
as fixed in `protocol/`. The core SHALL lower the quality and then the size to fit, and
SHALL refuse frames that do not match their stated size, that exceed the limits, or that
still do not fit. The server never learns that an image is a sticker. The sending client
enforces this.

#### Scenario: A busy clip still fits
- **WHEN** Alice makes a sticker from a clip whose frames compress badly
- **THEN** the core lowers quality, then size, and the result is at most 512 KB

#### Scenario: Too many frames
- **WHEN** the core is handed more frames than 3 seconds hold
- **THEN** it refuses them and sends nothing

### Requirement: Frames are read on the device
The app SHALL read the frames of the picked clip on the device with the platform's own
media framework, as upright, centre-cropped, square RGBA frames, and SHALL hand them to the
core, which alone encodes. The clip SHALL NOT be uploaded, its sound SHALL NOT be read, and
the app's private copy of it SHALL be deleted when the user is done. The client enforces
this.

#### Scenario: Portrait clip
- **WHEN** Alice picks a clip filmed upright on her phone
- **THEN** the sticker is upright and shows the middle square of the picture

#### Scenario: The copy is removed
- **WHEN** Alice sends, saves or cancels
- **THEN** the app's private copy of the clip is gone
