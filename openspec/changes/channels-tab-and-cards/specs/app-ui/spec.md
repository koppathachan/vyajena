## MODIFIED Requirements

### Requirement: Links in messages
The app SHALL draw `http://` and `https://` URLs in message text and in image
captions as tappable links, and SHALL NOT linkify anything else (no bare domains,
`mailto:` or `tel:`). Tapping a link SHALL open a confirm sheet showing the full
destination URL with Open, Copy and Cancel, and only Open SHALL hand the URL to
the OS browser (`url_launcher`, external). The app SHALL fetch no link preview and
SHALL open no connection itself; the one exception is a card its own user is making
(polaroid-cards: Only the author's device fetches a link). Where a detected link range overlaps a mention,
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
- **WHEN** a message contains a URL
- **THEN** the app shows no title, image or other preview for it and opens no
  connection until the user taps Open

### Requirement: Vyajena is a share target
The app SHALL register as an operating-system share target for plain text and
images so other apps' share sheets list Vyajena. When the user shares such content
to Vyajena, the app SHALL open the chat picker and, on a chosen chat, compose the
content there: shared text SHALL be sent as a text message, and a shared image
SHALL be sent through the normal image send path as a new attachment. When the shared
text is a single `https://` link, or a title followed by one, and the chosen chat is a
channel, the app SHALL open the New card screen with that link instead of sending, with a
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
