## ADDED Requirements

### Requirement: Sticker layers and blocks
The core SHALL accept with a cutout or with frames an optional RGBA text layer of the same
shape as the picture's square, and with frames an optional WAV of the same part of the clip.
Dart draws the text layer only; blending, scaling and encoding SHALL stay in the core. The
core SHALL give the app a sticker's text, and its sound as a file in the media cache that is
removed with the picture. The core enforces this.

#### Scenario: Text on every frame
- **WHEN** the core is given 36 frames and a text layer
- **THEN** every frame of the sticker shows the text

#### Scenario: Layer of the wrong size
- **WHEN** the text layer does not have the size it states
- **THEN** the core refuses it and sends nothing
