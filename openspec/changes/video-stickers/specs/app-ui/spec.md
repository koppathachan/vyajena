## ADDED Requirements

### Requirement: Make a video sticker
"New" in the sticker tray SHALL offer "From a video" next to photos on iOS and Android,
also on a phone that cannot cut out photos. The app SHALL let the user pick one clip, choose
where a part of at most 3 seconds starts, see that part loop without sound, and then send it
or add it to their stickers. A clip that cannot be read SHALL be reported and nothing sent.
The app enforces going through the core.

#### Scenario: Pick, choose, send
- **WHEN** Alice picks a 20-second clip, moves the start to the 8th second and taps Send in
  a DM
- **THEN** the seconds 8 to 11 are sent as a video sticker, which shows as sending until
  accepted

#### Scenario: Short clip
- **WHEN** Alice picks a clip of 2 seconds
- **THEN** the whole clip is used and there is nothing to choose

#### Scenario: Unreadable clip
- **WHEN** the phone cannot read the clip Alice picked
- **THEN** the app says so and sends nothing

### Requirement: Play a video sticker
A video sticker in a chat SHALL play by itself, without sound and without end, while it is
on screen, and SHALL NOT interrupt other audio. When the phone asks for reduced motion it
SHALL be a still picture. In the sticker tray and on "Your stickers" it SHALL be a still
picture. The app enforces this.

#### Scenario: Plays in the chat
- **WHEN** Bob opens a chat with a downloaded video sticker while his music plays
- **THEN** the sticker loops without a tap and the music goes on

#### Scenario: Reduced motion
- **WHEN** Bob's phone asks for reduced motion
- **THEN** he sees the sticker's first frame, standing still

#### Scenario: Still in the tray
- **WHEN** Alice opens the sticker tray with video stickers in it
- **THEN** each shows a still picture
