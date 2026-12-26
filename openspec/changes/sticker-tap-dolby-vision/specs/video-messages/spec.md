## ADDED Requirements

### Requirement: A video this phone cannot read
On Android, where there is no Dolby Vision decoder, the app SHALL decode a Dolby
Vision video from its HEVC or AVC base picture. A video with no base picture SHALL be
refused with "This phone can't read this kind of video.", and nothing is sent. The app
enforces this.

#### Scenario: An iPhone HDR clip
- **WHEN** Alice, on a Pixel, picks a Dolby Vision profile 8 clip
- **THEN** it is normalized and can be sent
