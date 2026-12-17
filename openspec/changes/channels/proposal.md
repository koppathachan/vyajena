## Why

The owner wants open, themed rooms, such as `#music`, that anyone on the server can
browse, join and leave at will, and read without joining. Today a server has only the
lobby, admin-run named groups and DMs. Each of those is a closed MLS group, so
reading one means being added to it.

## What Changes

- **One hidden channels group.** The server holds at most one MLS group of the new
  kind `channels`. Every member is in it, kept there the way the lobby is (an admin
  device adds each new device). The app never shows this group as a chat.
- **Channels are encrypted labels inside it.** A channel is a random 16-byte id plus
  a name in an encrypted `ChannelDirectory` that only the admin sends. Creating a
  channel, joining, leaving, opening and archiving never commit. Every channel post
  is one application message in the channels group, with the channel id in its
  encrypted `Content` and, in clear, in `Envelope.channel_id`.
- **Joined vs not joined is a per-user subscription.** Joining calls
  `Prefs.SetChannelSubscription`. Your devices learn your subscriptions from
  `MutePrefs` on every connect. The server sends wake pushes for a channel post
  only to its subscribers. A joined channel shows in the chat list and counts
  toward unread totals and the badge. An unjoined channel is browsed read-only from
  a Channels list and counts nowhere. Posting in an unjoined channel joins you.
- **Admin only** creates and archives channels. An archived channel is read-only
  and leaves the Channels list. Its history stays on each device. A new channel
  starts with only its creator joined.
- **`#` names.** Channels show as `#name`. The lobby shows as `#lobby` at the top of
  both lists and cannot be left; it can still be muted. Groups and DMs keep no
  prefix.
- **Owner-approved metadata (2026-12-17).** The server now sees which opaque channel
  each post belongs to and which channels each user subscribes to. It never sees
  names or content. Because the admin knows the names and runs the server, the
  operator can in practice learn "Bob follows #music". This is the same kind of
  data as `group_id` and the mute set today, at a finer grain.

Open decisions resolved (owner, 2026-12-17): the single-group model; per-channel
pushes through an opaque tag; admin-only creation; posting joins you; unjoined
channels never count; admins archive and never hard-delete; `#lobby` cannot be left;
new channels start unjoined. Limits: up to `MAX_CHANNELS` (200) channels, with names
of 1–32 characters.

`.proto` files touched: `admin.proto` (`CreateChannelsGroup`), `messaging.proto`
(`Envelope.channel_id`, `MutePrefs.subscribed_channel_ids`), `prefs.proto`
(`SetChannelSubscription`), `content.proto` (`Content.channel_id`,
`ChannelDirectory`). `PROTOCOL_VERSION` becomes 5.

## Capabilities

### New Capabilities
- `channels`: the channels group, the channel directory, posts, subscriptions, the
  push gate and how the app shows channels.

### Modified Capabilities
- `multi-group`: the lobby is shown as `#lobby`.

## Impact

- `protocol/`: the `0xF0A5` channels extension, channel limits and protocol version 5.
- `server/`: a migration (group kind `channels`, `channels_capable` KeyPackages,
  `envelopes.channel_id`, `channel_subscriptions`), the `Admin.CreateChannelsGroup`
  RPC, join notices for the channels group, envelope checks, the push gate and
  `Prefs`.
- `client/`: the channels group's lifecycle, the directory, routing posts to channel
  chats, subscriptions, and the `chats()`/`channels()` API.
- `bridge/` and `app/`: a Channels list, the channel screen, join and leave, and admin
  create and archive.
- Shared code it touches: the server's group kind and envelope write path, the push
  backlog queries, the client's outbox and `receive_application`, and `dm_by_chat`
  (channel chats resolve to the channels group). Membership logic for channels lives
  in its own modules (`server/src/channels/`, `client/src/channels/`).
- Old apps (protocol ≤ 4) never join the channels group. They keep the lobby, groups
  and DMs unchanged.
