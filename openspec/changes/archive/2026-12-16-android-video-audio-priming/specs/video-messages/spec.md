## MODIFIED Requirements

### Requirement: Recording and import
The app SHALL offer two sources for a video: in-app recording configured to H.264/MP4
and bounded to 30 seconds at capture (no transcode), and a gallery pick. A gallery
clip over the limit SHALL be trimmed with a 30-second slider, never rejected outright.
Both sources SHALL be normalized to canonical H.264/MP4 at the 480p/~1 Mbps target
within the advertised size limit before the core encrypts them. Normalizing SHALL
keep the source's sound: when the source has an audio track, the normalized clip
SHALL carry that audio as AAC with its samples, including when the source's AAC
starts with encoder priming before time zero. The app enforces this.

#### Scenario: Record a clip
- **WHEN** Bob records a video in the app
- **THEN** the camera captures H.264/MP4 bounded to 30 seconds, and it is sent with
  no transcode

#### Scenario: Trim an over-limit gallery clip
- **WHEN** Alice picks a 2-minute clip from the gallery
- **THEN** the app shows a 30-second trim slider and sends the trimmed, normalized clip

#### Scenario: A clip from an iPhone keeps its sound when sent from Android
- **WHEN** Alice, on Android, picks a gallery clip recorded on an iPhone (AAC whose
  first frames are encoder priming before time zero) and sends it
- **THEN** the normalized clip carries the AAC audio, and Bob hears it on his
  iPhone
