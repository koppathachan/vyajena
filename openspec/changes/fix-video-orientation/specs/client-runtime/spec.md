## ADDED Requirements

### Requirement: Normalized video is upright
Native video normalization SHALL produce an MP4 whose pixels are already in the
clip's capture (display) orientation, with no residual rotation metadata (an
identity display matrix; on Android the muxer orientation hint SHALL be 0). The
plugin SHALL bake the source's capture rotation into the output frames rather than
preserving stored pixels plus a rotation tag, because a rotation tag is honored
inconsistently by players across iOS, Android and the simulator — a portrait clip
left with a 90° tag plays sideways. The first frame handed to the core for the
ThumbHash SHALL be in that same upright orientation (iOS extracts it with the
preferred transform applied; Android SHALL rotate the retrieved frame by the
source rotation before returning its RGBA). The reported `width`/`height` SHALL be
the upright dimensions, matching the baked pixels. The client enforces this.

#### Scenario: Portrait recording baked upright
- **WHEN** Alice normalizes a portrait recording whose source stores landscape
  pixels with a 90° capture rotation
- **THEN** the plugin returns an MP4 whose frames are already upright (display
  orientation) with no residual rotation (identity matrix / orientation hint 0),
  and reports the upright `width`/`height`

#### Scenario: First frame is upright
- **WHEN** the plugin extracts the first frame of a rotated clip for the `Video`
  body's first-frame ThumbHash
- **THEN** the frame is in the capture (upright) orientation, so the poster blur
  the core computes from it is not sideways

### Requirement: Video orientation is verified on device
The baked-in rotation of the MediaCodec and AVFoundation normalize paths SHALL be
verified on a real device (and the simulator) with a portrait recording on both
platforms, because the GL-blit rotation and the export video-composition are not
reachable by the workspace's CI unit tests (they need a real hardware
encoder/device), as recorded for the original `video-messages` native spike. The
Dart dimension/aspect contract remains CI-unit-tested. The client enforces this.

#### Scenario: On-device check after build
- **WHEN** the normalize change is built and a portrait clip is sent between a real
  device and a receiver
- **THEN** the receiver shows the clip upright in both the poster and the
  full-screen player, confirming the bake (CI alone cannot exercise the codec path)
