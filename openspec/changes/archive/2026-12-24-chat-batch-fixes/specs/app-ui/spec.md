## ADDED Requirements

### Requirement: In-app sounds mix with other audio
The send blip and the incoming-message sound SHALL play mixed with other apps'
audio and SHALL NOT pause or interrupt it: on Android they SHALL request no audio
focus, and on iOS they SHALL play in the ambient category with mixing allowed,
which still obeys the ringer switch. While a video plays or a voice message is
recorded, a sound SHALL NOT change the audio session those set. The app enforces
this.

#### Scenario: Music keeps playing
- **WHEN** Alice listens to music in another app and sends a message with sounds on
- **THEN** the blip plays over the music and the music keeps playing
