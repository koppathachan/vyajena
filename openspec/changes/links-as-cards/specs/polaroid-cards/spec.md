## MODIFIED Requirements

### Requirement: Post a card in a channel
The app SHALL let a user post a polaroid card in any channel they can post in, `#lobby`
included, from the composer's attach menu. The core SHALL accept a card in any chat the user
can post in, so a link sent in a named group or a DM can be one too (app-ui: A link is sent as a
card). A card SHALL have a picture and MAY have a
caption, a link and a note. The core SHALL refuse a caption over `MAX_CARD_CAPTION_CHARS`
(60), a note over `MAX_CARD_NOTE_CHARS` (200), and a link that is not an `https://` URL of at
most `MAX_CARD_LINK_BYTES` (2048). When the user picks no picture and the link gives none,
the core SHALL draw a plain one. Post SHALL be disabled while the card has no picture,
caption, link or note. The client enforces this.

#### Scenario: A song in #music
- **WHEN** Alice makes a card with a song link in `#music`, writes a note and taps Post
- **THEN** her core sends one `Image` with `card.link` and `card.note` set, and Bob sees a
  polaroid in `#music`

#### Scenario: A photo with no link
- **WHEN** Alice posts a card with her own photo and a note, and no link
- **THEN** the card shows the photo and note, and has no link button

#### Scenario: Nothing on the card
- **WHEN** Alice opens New card and taps Post, or clears everything she had put on it
- **THEN** nothing is posted, and Post works again once any one part is there

#### Scenario: Not a web link
- **WHEN** Alice enters `http://example.com` or `javascript:alert(1)` as the link
- **THEN** the core refuses it and the app says the link must start with `https://`

#### Scenario: A card in a DM
- **WHEN** Alice sends Bob a song link as a card in their DM
- **THEN** Bob sees the polaroid there, and his device contacts no other host
