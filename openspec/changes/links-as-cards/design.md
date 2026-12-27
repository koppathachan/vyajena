# Design: links-as-cards

## D1. The New card screen, not a silent card
A link opens the screen that is already there; the user taps Post. Turning the text into a card
unseen would post a title and picture the user never saw, and would leave no way to send text.

```mermaid
flowchart LR
  T[Send a text] --> Q{one https link, no reply,\nmention or media?}
  Q -->|no| P[sent as text]
  Q -->|yes| N[New card, filled in from the link]
  N -->|Post| C[card]
  N -->|Send as plain text instead| P
  N -->|Back| K[text stays in the composer]
```

## D2. What it costs
The linked site sees the sender's address when New card opens, before the choice of plain text. For
a link that works only once, such as a sign-in link, that visit can use it up. A sent link was never
contacted before. The screen says that the device opens the link, and the privacy policy says when.

## D3. What stays text
A card carries no reply and no mention, and its note holds 200 characters. Where a card would lose
something the user wrote, the text is sent as it is. Two links make no card, as a card has one.

A shared text keeps its own rule: a title before the link is dropped, as the page gives the title.

## D4. Older apps
They show a card in a group or a DM as they show one in a channel: the card came with its own field
on a picture message, and nothing in it names the kind of chat.
