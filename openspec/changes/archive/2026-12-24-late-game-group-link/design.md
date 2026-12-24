# Design: late-game-group-link

## Decisions

**D1. The receiver repairs it, not the sender.** The starter cannot know whether every
other device holds the link, so waiting longer before the start would only make the race
rarer. The server's order is the same on every device, so a device can file the events
correctly as soon as it has the link.

```mermaid
sequenceDiagram
  participant A as Alice
  participant S as Server
  participant B as Bob
  participant M as Admin
  M->>S: commit: add Bob
  A->>S: GameStart
  M->>S: GroupSettings (link)
  S->>B: GameStart (no link yet: kept in the game group)
  S->>B: link
  B->>B: move the GameStart into the chat, show it
```

**D2. Moved events pass the rules of a live one.** For the channels the encrypted channel
id picks the chat, and an event without one, a start that names somebody else, or one after
the archive is hidden. Removals recorded in the group move with the events, so the fold
still voids what it should. The app gets the same events as for a live arrival.

**D3. An unused link is checked again from the stored message.** `GroupSettings` are kept
even when the link does not check out, so nothing has to be sent again: no proto change, and
it works when no admin is online. The device checks at each connect and whenever it checks
its game groups. The sender must still be an admin of the game group and have authority in
the chat, as on receipt.

Rejected: an admin sending the link again on a `GameGroupRequest`. It needs an admin online
and does nothing for an admin's own updated device.

## Risks

- A moved event keeps its place in this device's read order. If the user read newer
  messages in that chat in between, the game shows but does not count as waiting.
