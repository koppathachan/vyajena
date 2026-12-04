## ADDED Requirements

### Requirement: Voice recording haptics
The app SHALL emit haptic feedback when a voice-message recording starts and when it
ends, so the user can feel the recording's boundaries without watching the screen: a
firmer impact on start and a lighter tick on stop, emitted on both iOS and Android
via Flutter `HapticFeedback`, for both an explicit release and the auto-stop at the
duration limit. The haptic SHALL NOT gate, delay or alter the recorded audio, the
core's Opus/OGG encode, the waveform or anything on the wire (audio-messages:
Recording and encoding). The client enforces this.

#### Scenario: Haptic when recording starts
- **WHEN** Alice presses and holds the mic and voice recording begins
- **THEN** the device emits a firmer haptic impact as capture starts, and capture is
  not delayed by it

#### Scenario: Haptic when recording stops
- **WHEN** Alice releases the mic, or the auto-stop at the duration limit fires
- **THEN** the device emits a lighter haptic tick as recording ends

#### Scenario: Audio is unchanged by the haptic
- **WHEN** Alice records and sends a clip with the haptics enabled
- **THEN** the core still produces the same Opus/OGG mono blob and waveform it would
  without haptics, and no haptic signal appears anywhere on the wire
