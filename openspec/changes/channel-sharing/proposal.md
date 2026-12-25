# Proposal: channel-sharing

## Why

A new channel is easy to miss: the only sign is a dot on the Channels tab. And there is no
way to point somebody at a channel or a person: a typed `#music` is plain text, and the `@`
picker offers only the people already in the chat. The owner asked for both on 2026-12-25,
"like in Slack".

## What Changes

- Creating a channel posts "New channel #music" in `#lobby`, from the admin who made it.
  Everyone gets the usual message alert for it, unless they muted the lobby.
- `#` in the composer picks a channel, as `@` picks a person. The name is tappable for
  every reader and opens the channel, with its Join button.
- `@` also offers people who are not in the chat. Any `@name` is tappable and opens that
  person's profile.
- Share on a channel and on a person's profile sends that name to a chat the user picks.

Not in this change: links that work outside the app, an alert that names the channel on a
closed iPhone, and listing channels in the Contacts tab.

## Capabilities

### Modified Capabilities

- `channels`: a new channel is announced in `#lobby`.
- `message-content`: a `Mention` can name a channel.
- `app-ui`: the `#` picker, people outside the chat in the `@` picker, tappable names.
- `app-shell`: Share on a channel and on a member's profile.

## Impact

- Proto: `proto/vyajena/v1/content.proto`, one new `Mention` target. It is inside the
  encrypted content, so the server sees nothing new.
- App release only: device core, bridge and app. No server deploy, no `min_version` raise.
  An older app shows the same words as plain text.

Open decisions resolved (owner, 2026-12-25): the announcement is a message in `#lobby`, not
a separate alert; sharing means tappable names in chats, not channels in Contacts.
This replaces "no announcement for a new channel" in `channels-tab-and-cards`.
