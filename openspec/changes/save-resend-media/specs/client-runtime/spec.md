## ADDED Requirements

### Requirement: Forward media
The core SHALL send the picture or clip of a stored image or video message into another chat
on request, as a new message with a fresh `blob_id`, key and `msg_id`, whoever sent the
original. It SHALL take the media from its cache, or download it first, SHALL NOT encode it
again, and SHALL keep the caption but no mention. It SHALL refuse a message that is not an
image or a video, a card, a deleted message, also one deleted while it downloads, a chat that
cannot be sent to, and a clip over the maximum blob size the server advertises now. The core
enforces this.

#### Scenario: Alice forwards her photo to Bob
- **WHEN** Alice forwards a photo she sent in the lobby into her DM with Bob
- **THEN** her core uploads the same picture as a new blob under a new key, and Bob receives
  an ordinary `Image` with the same caption

#### Scenario: A received clip that is not downloaded yet
- **WHEN** Bob forwards a video from Alice that he never opened
- **THEN** his core downloads it, then sends it as a new `Video`

#### Scenario: Deleted meanwhile
- **WHEN** the `Delete` of a photo arrives while Bob's core downloads it to forward it
- **THEN** the core sends nothing and reports that the message is gone

#### Scenario: Expired
- **WHEN** Bob forwards a photo that is neither on his device nor on the server
- **THEN** the core reports it expired and sends nothing

### Requirement: Gallery copy of a picture
The core SHALL return the picture of a stored image message, on request, as a JPEG, or as a
PNG when the picture has transparent pixels, at its own size and with no metadata from the
message, its sender or its chat. It SHALL download the picture first when it is not on the
device, and SHALL refuse a deleted message. The core enforces this.

#### Scenario: A photo
- **WHEN** the app asks for the gallery copy of Alice's photo
- **THEN** the core returns a JPEG of the same width and height

#### Scenario: A sticker
- **WHEN** the app asks for the gallery copy of a sticker
- **THEN** the core returns a PNG that keeps the transparent background
