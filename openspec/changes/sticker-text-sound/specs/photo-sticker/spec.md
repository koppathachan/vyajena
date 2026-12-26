## ADDED Requirements

### Requirement: Stickers have no caption
The app SHALL NOT offer a caption in any way of sending a sticker, and the core SHALL send
every sticker without a caption or mentions. The client enforces this.

#### Scenario: Text in the message box
- **WHEN** Alice has typed "hello" and sends a sticker from the tray
- **THEN** the sticker goes without a caption and "hello" stays in the message box

### Requirement: Sticker limits
A sticker made from a cutout, imported or saved from a still picture in a chat SHALL be at
most 512 px on its longest side and 512 KB, as fixed in `protocol/`, keeping its
transparency. An imported picture without transparency SHALL get transparent round corners.
Stickers already saved SHALL be kept and sent unchanged, and a received picture SHALL be
accepted up to the limits of any image. The sending client enforces this.

#### Scenario: Large cutout
- **WHEN** Alice makes a sticker from a cutout of 3000 x 2000 pixels
- **THEN** the sticker is 512 px wide and at most 512 KB

#### Scenario: Saving a large received sticker
- **WHEN** Bob saves a 2048 px sticker that an older app sent
- **THEN** it shows in the chat as before, and the saved copy is at most 512 px and 512 KB
  with its transparency

#### Scenario: Imported photo
- **WHEN** Alice imports a photo without transparency and sends it from the tray
- **THEN** Bob sees a sticker with round corners, not a photo in a bubble

### Requirement: Text drawn into a sticker
The core SHALL blend a text layer it is given over the cutout, or over every frame of a
video sticker, before it trims, scales and encodes, so the text is part of the picture for
every client. The text itself SHALL also be stored inside the encrypted picture file for
reading aloud, and SHALL NOT be sent anywhere else. A receiver SHALL ignore a stored text that
is over its `protocol/` limit or not UTF-8. The client enforces this.

#### Scenario: Older app
- **WHEN** Alice sends a sticker with the text "Good night" to Bob, whose app is older
- **THEN** Bob sees the text in the picture

#### Scenario: Bad stored text
- **WHEN** a received sticker holds a stored text that is too long
- **THEN** the sticker shows normally and is labelled as one without text
