## MODIFIED Requirements

### Requirement: Play a video sticker
A video sticker in a chat SHALL play by itself, muted and without end, while it is on
screen, and SHALL NOT interrupt other audio. When the phone asks for reduced motion it SHALL
be a still picture. Wherever it is shown it SHALL be at most as large as its own pixels,
never stretched, and a tap SHALL NOT open it full screen. In the sticker tray and on "Your
stickers" it SHALL be a still picture. The app enforces this.

#### Scenario: Plays in the chat
- **WHEN** Bob opens a chat with a downloaded video sticker while his music plays
- **THEN** the sticker loops muted without a tap and the music goes on

#### Scenario: Not full screen
- **WHEN** Bob taps a video sticker of 320 pixels on a phone with 2 pixels a point
- **THEN** it stays in the chat, 160 points wide, and no full-screen view opens

#### Scenario: Reduced motion
- **WHEN** Bob's phone asks for reduced motion
- **THEN** he sees the sticker's first frame, standing still

#### Scenario: Still in the tray
- **WHEN** Alice opens the sticker tray with video stickers in it
- **THEN** each shows a still picture

## ADDED Requirements

### Requirement: Hear a video sticker
A video sticker with sound SHALL show a speaker mark and SHALL be muted until it is tapped.
A tap SHALL play it once from its start with sound and then mute it again; a tap while it
sounds SHALL mute it. At most one sticker or voice message SHALL sound at a time, and the
sound SHALL stop when the sticker leaves the screen, the chat closes or the app goes to the
background. The sound SHALL mix with other apps' audio and SHALL obey the iPhone's silent
switch. The app enforces this.

#### Scenario: Tap to hear
- **WHEN** Bob taps a video sticker with sound
- **THEN** it starts over, is heard once, and goes on looping muted

#### Scenario: One at a time
- **WHEN** a voice message plays and Bob taps a video sticker with sound
- **THEN** the voice message stops and the sticker is heard

#### Scenario: No sound inside
- **WHEN** Bob taps a video sticker without sound
- **THEN** it shows no speaker mark and nothing changes

### Requirement: Keep the sound of a clip
The video sticker screen SHALL offer "Keep sound", off at first, when the chosen clip has
sound, and SHALL let the user hear the result before sending. The app enforces going through
the core.

#### Scenario: Left off
- **WHEN** Alice sends a video sticker without touching "Keep sound"
- **THEN** the sticker holds no sound

### Requirement: Add text to a sticker
While a sticker is made from a photo, from several photos or from a clip, the app SHALL offer
one text of at most 60 characters that the user drags into place, with three sizes and six
colours, always outlined. Text SHALL never be cut off: a size at which it does not fit in
three lines or would break a word SHALL NOT be offered, and typing SHALL stop where the
smallest is full. It SHALL draw Latin, Malayalam and emoji. The app enforces
this.

#### Scenario: Malayalam text
- **WHEN** Alice adds "ശുഭരാത്രി" to a sticker and sends it
- **THEN** the sticker shows the word with its joined letters, as in the preview

#### Scenario: Long text
- **WHEN** Alice types until three lines of the smallest size are full or she has 60
  characters
- **THEN** all of it shows, and no more can be typed

#### Scenario: Read aloud
- **WHEN** Bob's screen reader reaches a sticker with the text "Good night"
- **THEN** it says that it is a sticker and "Good night"

### Requirement: Sticker size in the chat
A transparent picture without a caption SHALL be drawn at most 180 logical pixels on its
longest side, whenever it was sent. Photos and pictures with a caption SHALL keep their size.
The app enforces this.

#### Scenario: Old sticker
- **WHEN** Bob opens a chat with a 2048 px sticker from last week
- **THEN** it is 180 points on its longest side
