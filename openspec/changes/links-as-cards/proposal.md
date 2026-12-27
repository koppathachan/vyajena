# Links as cards

## Why
The owner wants every shared link to go out as a card by default (2026-12-27). Until now only a link
shared from another app into a channel did; a link typed or pasted in a chat went out as bare text.

## What Changes
- Sending a text with one `https://` link opens New card with that link, in every chat. Other words
  become the note. "Send as plain text instead" is one tap away.
- A link shared from another app opens New card for groups and DMs too, not only for channels.
- The core accepts cards in named groups and DMs.

## Open decisions
None of the architecture document's open decisions are touched. The rule that only the author's
device contacts a linked site, once and for a card, stays; it now happens for more links.

## Impact
- Specs: `app-ui` (`Links in messages`, `Vyajena is a share target` changed; `A link is sent as a
  card` added), `polaroid-cards` (`Post a card in a channel` changed).
- App and device core. No `.proto`, server or database change.
- `docs/privacy-policy.md` and `docs/architecture-decisions.md` say when a site is contacted.
- Builds on `channels-tab-and-cards`, which is archived first.
