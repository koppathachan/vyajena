## MODIFIED Requirements

### Requirement: Links in messages
The app SHALL draw `http://` and `https://` URLs in message text and in image
captions as tappable links, and SHALL NOT linkify anything else (no bare domains,
`mailto:` or `tel:`). Tapping a link SHALL open a confirm sheet showing the full
destination URL with Open, Copy and Cancel, and only Open SHALL hand the URL to
the OS browser (`url_launcher`, external). The app SHALL fetch no link preview and
SHALL open no connection itself; the one exception is a card its own user is making
(polaroid-cards: Only the author's device fetches a link), which includes the New card screen that
sending a link opens (A link is sent as a card). Where a detected link range overlaps a mention,
the mention SHALL be drawn and the link range dropped. Links SHALL behave the same
in the lobby, named groups and DMs. The app enforces this.

#### Scenario: Tap a link
- **WHEN** Alice's message says "see https://example.com/x" and Bob taps the URL
- **THEN** a sheet shows "https://example.com/x" with Open, Copy and Cancel, and
  Open launches the external browser

#### Scenario: Only http/https
- **WHEN** a message says "visit example.com or mail a@b.com"
- **THEN** neither "example.com" nor "a@b.com" is tappable

#### Scenario: Link in a caption
- **WHEN** an image is captioned "https://example.com/photo"
- **THEN** the caption shows the URL as a tappable link under the image

#### Scenario: Link overlapping a mention
- **WHEN** a message's text has a mention span over the same characters as a
  detected URL
- **THEN** the app draws the mention and does not draw a second link over it

#### Scenario: Nothing is fetched
- **WHEN** a message that was received or sent as text contains a URL
- **THEN** the app shows no title, image or other preview for it and opens no
  connection until the user taps Open

### Requirement: Vyajena is a share target
The app SHALL register as an operating-system share target for plain text and
images so other apps' share sheets list Vyajena. When the user shares such content
to Vyajena, the app SHALL open the chat picker and, on a chosen chat, compose the
content there: shared text SHALL be sent as a text message, and a shared image
SHALL be sent through the normal image send path as a new attachment. When the shared
text is a single `https://` link, or a title followed by one, the app SHALL, whichever chat was chosen,
open the New card screen with that link instead of sending, with a
choice to send it as plain text. The share
entry point SHALL hand only the raw shared content to the app; all encryption and
sending SHALL happen in the app through the core, so no key, ciphertext or
decrypted message crosses the share boundary. If no user is registered on the
device yet, the app SHALL ignore the share with a brief notice rather than compose.
On Android the app enforces this; on iOS the share extension target is completed
with the owner's signing (its own bundle id, provisioning and App Group) before it
appears.

#### Scenario: Share text from another app
- **WHEN** another app shares the text "look at this" to Vyajena and the user picks
  the lobby
- **THEN** the lobby receives "look at this" as a new text message

#### Scenario: Share a photo from the gallery
- **WHEN** the gallery shares one photo to Vyajena and the user picks a DM
- **THEN** the DM receives the photo as a new image message through the normal
  image send path

#### Scenario: Shared content never carries crypto
- **WHEN** content is shared to Vyajena
- **THEN** the share entry point passes only the raw text or image to the app, and
  the app's own core call does the encryption and sending

#### Scenario: Share before onboarding
- **WHEN** content is shared to Vyajena but no user is registered on the device
- **THEN** the app shows a brief notice and does not open the picker or send

#### Scenario: Share a song to a channel
- **WHEN** a music app shares a song link to Vyajena and Alice picks `music`
- **THEN** the New card screen opens with the link, and nothing is sent until she taps Post

#### Scenario: Share a link to a person
- **WHEN** the browser shares a link to Vyajena and Alice picks her DM with Bob
- **THEN** the New card screen opens with the link, and "Send as plain text instead" sends the text

## ADDED Requirements

### Requirement: A link is sent as a card
The app SHALL open the New card screen in place of sending when the user sends a text that holds
exactly one URL and it is an `https://` link, in every chat. Any other
words of the text SHALL be the card's note, so nothing the user wrote is lost. The screen SHALL
offer to send the text as it was written instead. Nothing SHALL be sent until the user chooses one
of the two; going back SHALL leave the text in the composer. The text SHALL be sent as text, without
opening the screen, when it is a reply, mentions someone, goes with a photo or video, or has more
words than a note holds. Forwarding a message SHALL NOT turn it into a card. The app enforces this.

#### Scenario: Only a link
- **WHEN** Alice pastes `https://example.com/a` in a group and taps Send
- **THEN** New card opens with the link and fills in from its page, and Post sends the card

#### Scenario: Words with the link
- **WHEN** Alice writes "for the drive home https://example.com/a" to Bob and taps Send
- **THEN** New card opens with the link, and "for the drive home" is the note on its back

#### Scenario: Sent as text after all
- **WHEN** Alice taps "Send as plain text instead"
- **THEN** her text goes out as she wrote it

#### Scenario: Changed her mind
- **WHEN** Alice goes back from New card
- **THEN** nothing was sent, and her text is still in the composer

#### Scenario: A reply with a link
- **WHEN** Alice replies to Bob with a link, or mentions him next to it
- **THEN** it is sent as text, with the reply or the mention
