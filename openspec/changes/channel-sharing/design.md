# Design: channel-sharing

## Decisions

**D1. The announcement is an ordinary lobby message.** The device that creates the channel
queues it. It needs no server change, wakes people through the existing push path, and
follows the lobby's mute.

```mermaid
sequenceDiagram
  participant A as Admin's phone
  participant S as Server
  participant B as Bob's phone
  A->>S: ChannelDirectory (channels group, silent)
  A->>S: "New channel #music" (lobby)
  S-->>B: usual wake push, if Bob is offline
  S->>B: both messages, in the server's order
  B->>B: show the message, tap opens #music
```

Rejected: waking everyone for the `ChannelDirectory`. It needs a server deploy, and a closed
iPhone could still show only general text, since the extension does not decrypt messages.

**D2. The channel and its announcement are stored together.** The new channel, its queued
directory and the lobby message are written in one store transaction, so a crash leaves all
or none, and a create that fails posts nothing. Sending is the outbox's job, as for any
message.

**D3. A channel is a new `Mention` target.** `Mention.target` gains the 16-byte channel id.
The range rules, the caption support and the encryption stay as they are. An app that does
not know the target drops the mention and shows the text, so no version gate is needed.
Rejected: finding `#name` in the text on receipt. An archived name can be used again, so a
name is not an identity.

**D4. The reader's device decides what a channel name shows.** It draws `#` and the name in
its own directory. If it does not know the channel yet, it shows the sender's words, not
tappable, and redraws when the directory arrives.

**D5. A person outside the chat is a plain user mention.** They are not told, because they
do not get the message. The picker says so on their row, below the chat's own members. This
needs no wire change.

**D6. Share reuses the forward picker** and sends one message holding only the name.

**D7. The dot stays.** The dot itself still changes no count; the lobby message does. The
dot's scenario in `channels-tab-and-cards` (not archived yet) said Bob's unread count does
not change when a channel is created. It now says the channel adds nothing to it.

**D8. The app reads every named channel, archived ones too,** through one new core call,
`known_channels`. The Channels list leaves out archived channels the user never joined, and
a tapped name must still open those read-only.

## Risks

- The announcement counts as unread in `#lobby` for everyone, by design.
- An admin's older app creates a channel without announcing it.
