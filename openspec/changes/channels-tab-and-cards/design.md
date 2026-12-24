# Design: channels-tab-and-cards

## D1 Channels are a tab, one list
Owner, 2026-12-23: the `#` tab sits between Chats and Contacts, with a single list and no
"joined" headings. The tab is shown only when the device has the channels group. Joined
channels also stay in Chats, and `#lobby` stays first in the list, as change `channels`
decided. The icon in the Chats bar goes away.

An admin sees the tab before there is a channels group: creating the first channel is what
makes the group. The Mac app reached Channels through the Chats button too, so its rail gets
the same destination.

A new channel sends no message and no push. A dot on the tab is its only sign, so the dot
also appears once after the update for channels the user never opened the list to see. What
was seen is kept per device and never sent.

## D2 A card is an `Image` with an extra field
`Image` gets an optional `card` (link and note). The caption is `Image.caption`.

- An app without this change shows the picture with its caption, not "needs a newer app
  version". It does not show the link or the note.
- Upload, padding, download, delete, expiry and forwarding are the picture's own paths.
- The server sees one more picture message, nothing else.

Rejected: a new `Content` body, which older apps could not show at all.

So every card has a picture. If the user has none, the core draws a plain one.

## D3 The author's device fetches the link, once
Owner, 2026-12-23. The server must not learn the link, so it cannot fetch for the user. If
readers fetched, the site would see every member who scrolled past.

```mermaid
sequenceDiagram
  participant A as Alice's phone
  participant W as Linked site
  participant S as Server
  participant B as Bob's phone
  A->>W: GET the page, then its picture (once, while making the card)
  A->>A: make a WebP, encrypt
  A->>S: ciphertext only
  S->>B: ciphertext only
  Note over B,W: Bob's phone contacts the site only when he opens the link
```

Cost: the linked site and the host of its picture see Alice's IP address, as if she had
opened the link. The New card screen says so.

The core does it, not Dart (Flutter opens no connection). It never uses the pinned server
connection or its keys. The limits, in `protocol::cards`: HTTPS only, at most 5 redirects,
10 seconds in all, 2 MiB of page, 8 MiB of picture, and no private, loopback or link-local
address, checked on the address it connects to after each redirect. It sends no cookies, no
referrer and one fixed generic `User-Agent`, and logs no URL. Certificates are checked
against a bundled root list, so no platform setup is needed.

The picture goes through the normal picture pipeline, which re-encodes it and drops its
metadata.

**Checked on 2026-12-23** from a desktop with a generic `User-Agent`, reading the
`og:title` and `og:image` tags:

| Site | Title and picture | Note |
|---|---|---|
| Spotify, YouTube Music, Apple Music | yes | tags in the first 4 KB |
| YouTube | yes | tags about 830 KB into the page, so the limit is 2 MiB |
| SoundCloud | no | page loads, no tags |
| Gaana (home page) | no | refuses with 403 |

**Built and tried on 2026-12-23** from a desktop, all with TLS 1.3 and in 0.7 to 2.2 s: Spotify,
YouTube, YouTube Music, Apple Music, Vimeo, SoundCloud and JioSaavn gave a title and a
picture. The binary size and a real phone are still to be checked (task 2.1).

The core stops reading as soon as it has both tags. No per-site code: where a site gives
nothing, the user writes the caption and picks a picture.

## D4 Two taps on one card
Owner, 2026-12-23: the card flips, and it also opens the song. A round button on the picture
opens the link. A tap anywhere else flips. The button is hidden while the back is shown.

Links in messages open a sheet with the full URL first, because text can hide where a link
goes. A card shows the link's real host under the caption and opens at once.

The link opens outside the app (owner's preference). A player inside would need a web page
from the music service, which would contact it for every reader who scrolls past.

## D5 The tilt is computed, not sent
The angle comes from the message id: between -4° and 4°, never within 1° of straight. It
looks random, stays the same after scrolling and restarts, and is the same for everyone.

## D6 Handwriting
Caveat (SIL Open Font License), bundled with the app. It lacks many scripts, Malayalam and
Devanagari among them, which fall back to the system font. The note scrolls if larger text
does not fit.

## D7 The back is never blank
Owner, after trying it on a phone: the back needs defaults as the front has. Each reader's app
makes them from the caption and link it already has, so nothing is sent in Alice's name that she
did not write, and cards posted earlier get them too.

## D8 New card starts with the link and is made on the card
Owner, after trying it: the link first, above the card; the card large and the main thing;
after pasting, the whole card with its defaults; and a way to turn it over before posting,
still in edit mode. "For #channel" and "Choose a picture" stay.

- **One card, edited in place.** The caption is written on the front and the note on the ruled
  lines of the back, instead of in form fields below a small preview. The sides are the same
  widgets the chat draws, scaled up to the screen's width (at most 360, as in the owner's
  other app), so the preview cannot drift from the posted card.
- **Turning.** A round button on the card, and a tap on the paper or picture, as in the chat.
  A tap on the text edits it. The new card is not tilted: its tilt comes from a message id it
  does not have yet.
- **No earlier fetch.** The screen already fetched a pasted link at once, and a typed one when
  the field was left. That is unchanged, so the privacy pages stay right. The Paste button
  reads the clipboard only when tapped.
- **The host and the play button** need what only the core decides: which host a link has and
  whether it is a player site. `CardDefaultsView` gets the same `link` a received card has,
  made without network, so it is there even when the site gave nothing. No change to the wire,
  the server or the database.
