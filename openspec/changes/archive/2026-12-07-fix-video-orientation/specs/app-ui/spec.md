## ADDED Requirements

### Requirement: Video shows in capture orientation
A video message's poster and its full-screen player SHALL display the clip in its
upright capture orientation; a portrait clip SHALL NOT render rotated 90°
(sideways). The bubble SHALL be laid out at the displayed orientation's aspect
ratio (the `Video` body's reported `width`/`height`), and both the first-frame
ThumbHash blur and the downloaded first frame SHALL appear upright, so the blur,
the first frame, the bubble aspect and the full-screen playback all agree. The app
relies on the normalized clip being upright (rotation baked in, no residual tag) so
it does not depend on the video player applying a display matrix. The app enforces
this.

#### Scenario: Portrait video poster is upright
- **WHEN** Bob receives a portrait video and the bubble shows its first-frame
  ThumbHash blur before download
- **THEN** the blur is upright and the bubble is laid out at the clip's portrait
  aspect ratio, not sideways or cropped to a mismatched (landscape) box

#### Scenario: Portrait video plays upright
- **WHEN** Bob taps the bubble and the clip opens in the full-screen player
- **THEN** the video plays upright in its capture orientation, and the downloaded
  first frame drawn in the bubble is upright and matches the player
