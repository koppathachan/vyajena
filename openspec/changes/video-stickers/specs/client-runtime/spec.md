## ADDED Requirements

### Requirement: Video sticker encode
The core SHALL turn RGBA frames into one animated WebP that loops without end, with
transparent rounded corners, within the limits of video-sticker: Video sticker limits, and
SHALL compute the ThumbHash from the first frame and record the `width` and `height`. The
result SHALL go through the existing image send path and saved sticker store with no
further encode. Picked pictures that are animated are still reduced to their first frame
(Image encode pipeline). The core enforces this.

#### Scenario: Frames become a loop
- **WHEN** the app hands the core 36 frames of 320×320
- **THEN** the core makes one animated WebP of 36 frames over 3 seconds that loops, with a
  ThumbHash that reads as transparent

#### Scenario: Saved and sent again
- **WHEN** Bob saves a video sticker Alice sent and sends it in another chat
- **THEN** the bytes he sends are the bytes Alice made, still animated
