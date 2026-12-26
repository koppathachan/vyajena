## MODIFIED Requirements

### Requirement: Video sticker is an animated image
A video sticker SHALL be sent as an ordinary `Image` body (photo-sticker: Sticker is an
image) whose WebP is animated and loops without end, with no new `Content` body, no new RPC
and no proto change. It MAY carry sound inside the WebP file (Sound in a video sticker). Its
corners SHALL be transparent, so every client draws it as a sticker. It SHALL ride the
existing image blob path unchanged, and a client that knows nothing of video stickers SHALL
show it as a picture, never as an error. The client enforces this.

#### Scenario: Alice sends a video sticker
- **WHEN** Alice sends a video sticker in a DM with Bob
- **THEN** her core sends one `Content` with an `Image` body that references an animated
  WebP with transparent corners, and no key outside the ciphertext

#### Scenario: Bob's app is older
- **WHEN** Bob's app has no video sticker feature
- **THEN** he receives it as a transparent picture without sound through the normal image
  bubble and nothing fails

### Requirement: Video sticker limits
A video sticker SHALL be at most 3 000 ms, 12 frames a second, 384 px on a side and 512 KB
with its sound, as fixed in `protocol/`. The core SHALL lower the quality and then the size
to fit, and SHALL refuse frames that do not match their stated size, that exceed the limits,
or that still do not fit. The server never learns that an image is a sticker. The sending
client enforces this.

#### Scenario: A busy clip still fits
- **WHEN** Alice makes a sticker with sound from a clip whose frames compress badly
- **THEN** the core lowers quality, then size, and the result with its sound is at most
  512 KB

#### Scenario: Too many frames
- **WHEN** the core is handed more frames than 3 seconds hold
- **THEN** it refuses them and sends nothing

### Requirement: Frames are read on the device
The app SHALL read the frames of the picked clip on the device with the platform's own
media framework, as upright, centre-cropped, square RGBA frames, and SHALL hand them to the
core, which alone encodes. It SHALL hand the core the clip's sound only when the user chose
to keep it. The clip SHALL NOT be uploaded, and the app's private copy of it SHALL be deleted when
the user is done. The client enforces this.

#### Scenario: Portrait clip
- **WHEN** Alice picks a clip filmed upright on her phone
- **THEN** the sticker is upright and shows the middle square of the picture

#### Scenario: The copy is removed
- **WHEN** Alice sends, saves or cancels
- **THEN** the app's private copy of the clip is gone

## ADDED Requirements

### Requirement: Sound in a video sticker
The core SHALL store the kept sound as mono OGG/Opus in a block of the WebP file that other
readers skip, so saving, sending again and forwarding keep it. A receiving core SHALL ignore
a block that is not such a sound or is over its `protocol/` limits, and SHALL then treat the
sticker as silent. The client enforces this.

#### Scenario: Sound survives saving
- **WHEN** Bob saves Alice's video sticker with sound and sends it to Carol
- **THEN** Carol can hear it

#### Scenario: Broken sound
- **WHEN** a received video sticker holds a sound block that is not Opus
- **THEN** it plays as a silent sticker and offers no sound
