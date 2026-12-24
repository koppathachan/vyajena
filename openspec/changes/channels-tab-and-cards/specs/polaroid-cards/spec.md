## ADDED Requirements

### Requirement: Post a card in a channel
The app SHALL let a user post a polaroid card in any channel they can post in, `#lobby`
included, from the composer's attach menu. A card SHALL have a picture and MAY have a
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

### Requirement: The link fills in the card
The New card screen SHALL start with the link: a field for it above a large, empty card, with a
button that pastes. When the user gives a link, their own core SHALL fetch that page and the
card SHALL fill in from it: the page's title as the caption, its picture as the card's
picture, and the link's host. The fetch SHALL happen once for a given link, when it is pasted
or shared, or for a typed link when the user leaves the field or posts; that one result SHALL
serve the preview and the posted card. The user SHALL be able to change or clear the caption
and the picture, and text the user already typed SHALL NOT be replaced. The screen SHALL say
that the site can see the user's device before a link is given. When the fetch fails or the
page offers nothing, the screen SHALL say so and stay usable. The client enforces this.

#### Scenario: It starts with the link
- **WHEN** Alice opens New card in `#music`
- **THEN** she sees "For #music", the link field and, below it, a large empty card, and no
  site has been contacted

#### Scenario: Defaults from a song link
- **WHEN** Alice pastes a link to a song whose page names a title and a picture
- **THEN** the keyboard closes and the card shows both and the site's name, and she can
  change either before posting

#### Scenario: A link typed by hand
- **WHEN** Alice has typed half of a link
- **THEN** nothing is fetched until she leaves the field or posts

#### Scenario: The site gives nothing
- **WHEN** the page has no title or picture, refuses the request or cannot be reached
- **THEN** the screen says so, and Alice can still write a caption, pick a picture and post

#### Scenario: Typed first
- **WHEN** Alice types a caption while the page is still loading
- **THEN** her caption stays

#### Scenario: Shared from a music app
- **WHEN** Alice shares a song to `#music` from another app
- **THEN** New card opens with the link in place and the card filled in from it

### Requirement: The new card is edited on the card
The New card screen SHALL show the card as it will be posted, larger than in the chat and
without the tilt: the front with its picture, caption, host and link button, and the back with
the note, date and the user's name. The caption SHALL be written on the front and the note on
the back. A button on the card SHALL turn it over, and so SHALL a tap on it outside the text
and the buttons, with the same turn and the same reduced-motion behaviour as a posted card. An
empty back SHALL show what readers will see there without a note; this text SHALL NOT be sent.
Turning the card SHALL lose nothing and SHALL fetch nothing. A screen reader SHALL reach the
fields and buttons of the side shown and none of the other side. The app enforces this.

#### Scenario: Try the flip
- **WHEN** Alice has pasted a song link and turns the card over
- **THEN** the back shows the song's title, "Listen on" and the site, with today's date and her
  name, and nothing has been posted

#### Scenario: Write on the back
- **WHEN** Alice writes a note on the back, turns the card to the front, and posts it
- **THEN** the card is posted with that note and the caption from the front

### Requirement: Only the author's device fetches a link
The core SHALL fetch a card's link only on the author's device and only while the card is
being made. No device SHALL contact the linked site because a card was received, shown,
flipped or forwarded. The core SHALL NOT send the link to the server outside the encrypted
`Content`, and SHALL NOT log it. The client enforces this.

#### Scenario: Bob scrolls past
- **WHEN** Bob receives Alice's card, sees it and flips it
- **THEN** his device downloads only the encrypted picture from the server and contacts no
  other host

### Requirement: Fetching a link is bounded
The core SHALL fetch over HTTPS only, with certificates checked, on a connection separate
from the server's. It SHALL follow at most `MAX_CARD_REDIRECTS` (5) redirects, stop after
`CARD_FETCH_TIMEOUT` (10 seconds), and read at most `MAX_CARD_PAGE_BYTES` (2 MiB) of page and
`MAX_CARD_PICTURE_BYTES` (8 MiB) of picture. It SHALL refuse to connect to a private,
loopback or link-local address, checked on the address it connects to at every step. It
SHALL send no cookies, no referrer and nothing that names the user, device or app. The
client enforces this.

#### Scenario: A redirect into the home network
- **WHEN** a link redirects to `https://192.168.1.1/`, or to a name that resolves to it
- **THEN** the core does not connect, and the card gets no defaults

#### Scenario: A page that never ends
- **WHEN** a page sends more than `MAX_CARD_PAGE_BYTES` without a title or picture
- **THEN** the core stops reading and the card gets no defaults

### Requirement: A card flips and opens its link
The app SHALL draw a card as a polaroid: picture, caption and the link's host on the front;
note, date and sender on the back. When a card has no note, the back SHALL show the caption and
where the link leads instead, or that there is no note when it has neither, in a colour that sets
it apart from a written note; this text SHALL NOT be sent. Tapping the card SHALL flip it. A button on the picture
SHALL open the link outside the app, in the app that handles it or the browser, and SHALL be
present only on the front of a card that has a link. It SHALL show a play symbol for known
music and video sites and an open symbol otherwise. A long press SHALL open the message menu
as for any message. With reduced motion on, the sides SHALL swap without turning. Both
actions SHALL be available to a screen reader. The app enforces this.

#### Scenario: Listen to the song
- **WHEN** Bob taps the button on Alice's card with a Spotify link
- **THEN** the link opens in Spotify, or in the browser if Spotify is not installed

#### Scenario: Read the back
- **WHEN** Bob taps the card outside the button
- **THEN** it turns over and shows Alice's note, and the button is gone until it turns back

#### Scenario: Nothing written on the back
- **WHEN** Alice posts a song card without a note and Bob turns it over
- **THEN** the back shows the song's title and the site it plays on, with the date and her name

### Requirement: Every card has its own tilt
The app SHALL draw each posted card slightly tilted, by an angle taken from its message id:
at least `MIN_CARD_TILT_DEGREES` (1) and at most `MAX_CARD_TILT_DEGREES` (4) to either side.
The angle SHALL be the same each time the card is drawn and on every device, and SHALL NOT be
sent. The client enforces this.

#### Scenario: Two cards
- **WHEN** Alice and Carol each post a card
- **THEN** each has a tilt from its own message id, and Bob sees the same tilts after
  restarting the app
