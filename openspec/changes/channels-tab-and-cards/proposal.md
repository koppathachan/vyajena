# Channels tab and polaroid cards

## Why
Nobody notices channels: the list sits behind one icon in the Chats bar. And a song shared
in a channel is a bare URL, so nothing about it invites a listen.

## What Changes
- Channels get their own `#` tab: one list, not split into joined and not joined, with a
  Join button on channels the user has not joined and a dot when there is a new one.
- A polaroid card can be posted in a channel: a picture and caption on the front, a
  handwritten-style note on the back. Tapping flips it. Each card has its own slight tilt.
- A card can carry a link. Its button opens the link outside the app. The link fills in the
  picture and caption while the card is made, and the user can change both.
- A link shared to Vyajena from another app can become a card.
- **Changes a rule:** "the app fetches no link preview" gets one exception. The author's own
  device fetches the page once, only while they make a card. Readers fetch nothing.

Not in this change: the iOS share extension's Xcode target and signing, playing music
inside the app, and any announcement or push for a new channel.

## Capabilities
### New
- `polaroid-cards`
### Modified
- `app-shell` (tabs), `app-ui` (links, share target), `message-content` (`Image.card`)

## Impact
- Proto: `proto/vyajena/v1/content.proto`, one new optional field on `Image`. Not visible to
  the server. No server, relay, push or `min_app_version` change.
- Core: a small HTTPS fetcher, separate from the pinned server connection.
- Docs: the invariant in `openspec/config.yaml`, `docs/architecture-decisions.md`, and the
  privacy policy in its three places.

Open decisions resolved: own tab, one list, cards as channel posts, links open outside the
app (owner, 2026-12-23).
