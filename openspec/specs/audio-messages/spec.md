# audio-messages Specification

## Purpose
TBD - created by archiving change audio-messages. Update Purpose after archive.
## Requirements
### Requirement: Audio messages
An `Audio` body SHALL carry a 16-byte `blob_id`, a 256-bit `blob_key`, the
`blob_size`, the `duration_ms` (at most `protocol::audio::MAX_AUDIO_DURATION_MS`),
and a bounded `waveform` of amplitude peaks (at most
`protocol::audio::MAX_AUDIO_WAVEFORM_BYTES`). It SHALL reference exactly one Opus
mono clip in an OGG container stored as an encrypted blob (blob-store), and SHALL
carry no video, no album and no second track. The `blob_key` SHALL travel only
inside the encrypted `Content` and SHALL never appear in an `Envelope` or any RPC.
A client built before `Audio` SHALL show the unknown-body placeholder
(message-content: Inner content format). The client enforces this.

#### Scenario: Alice sends a voice message
- **WHEN** Alice records and sends a 20-second clip
- **THEN** her core encrypts one `Content` whose `Audio` body holds the blob id,
  the blob key, the size, `duration_ms` 20000 and the waveform, and no key appears
  outside the ciphertext

#### Scenario: Old client receives audio
- **WHEN** a client that predates `Audio` decrypts a voice message
- **THEN** it shows the "needs a newer app version" placeholder and does not fail

### Requirement: Recording and encoding
The core SHALL own the audio transform: given recorded audio it SHALL produce Opus
mono in an OGG container at the voice bitrate, SHALL refuse a clip longer than
`protocol::audio::MAX_AUDIO_DURATION_MS` or one whose encoded blob would exceed
`protocol::blob_store::MAX_BLOB_BYTES`, and SHALL compute the `waveform` peaks.
Dart SHALL never encode Opus or compute the waveform for the wire. The core
enforces this.

#### Scenario: Clip is encoded to Opus/OGG
- **WHEN** Alice records a clip
- **THEN** the core sends an OGG/Opus mono blob at the voice bitrate, with a
  computed waveform and `duration_ms` set

#### Scenario: Too long
- **WHEN** Alice records past `MAX_AUDIO_DURATION_MS`
- **THEN** the core refuses it with a clear error and sends nothing

### Requirement: Audio stays encrypted
An audio reference and its waveform SHALL travel only inside the encrypted
`Content`; the blob the server stores SHALL be ciphertext with no key. The server
SHALL send the same wake ping for a voice message as for any other, with the one
fixed text "New message". The client and the server enforce this.

#### Scenario: Voice message while Bob is offline
- **WHEN** Alice sends a voice message while Bob's phone has no open stream
- **THEN** the server queues one `APPLICATION` envelope and sends Bob's phone one
  wake ping with the text "New message", the same as for a plain message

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

