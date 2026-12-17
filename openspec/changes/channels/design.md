## Context

Reading a conversation under E2EE means holding its MLS group state. "Read without
joining" therefore needs every user in every channel's group. A group per channel
would cost one commit per channel for each new user. It would also add one weekly leaf
rotation per channel for every device, and need the admin's device online for each.
The owner chose a single group instead (2026-12-17).

## Goals / Non-Goals

Goals: open channels anyone can browse, read, join and leave, with no commit for
channel operations; per-channel wake pushes; fit the one unread rule (#169).

Non-goals: history from before a device joined the channels group (MLS gives none;
device-history-sync may add it later); per-channel mute separate from leaving;
channels for old apps; federation of channels.

## Decisions

### D1. One channels group, channels as encrypted labels
The server holds at most one group of kind `channels`. Every channel post is an
application message in it, and the encrypted `Content.channel_id` names the
channel. Channel names live in an encrypted `ChannelDirectory`, so the invariant
"group settings travel only inside encrypted messages" still holds. Cost: one extra
MLS group, and one commit per new device in total.

Rejected: one MLS group per channel (cost above). Also rejected: lazy "add on first
open", which needs server-visible names and the admin's device online.

```mermaid
flowchart LR
  A[Alice's phone] -- "APPLICATION, group = channels,\nchannel_id = 16B tag,\nContent.channel_id = same (encrypted)" --> S[server]
  S -- "queue for every channels-group device" --> B[Bob's phone]
  S -- "wake push only if user subscribes to channel_id" --> P[APNs / FCM]
  B -- "decrypt, file under Content.channel_id" --> C[(#music chat)]
```

### D2. Opaque clear tag for pushes (owner-approved metadata)
The iOS notification extension decrypts nothing (notification-fixes). The device
therefore cannot filter pushes per channel, and the server must know. `Envelope.channel_id`
carries the random channel id in clear. `channel_subscriptions(username, channel_id)`
is a private per-user set, like `muted_conversations`. The push gate and the
catch-up sweep count a channel post only for subscribers. The server learns
which opaque channel a post is in and who subscribes to which channel. It never
learns a name. The wake payload is unchanged. Owner approved, 2026-12-17.

A forged tag can only misroute pushes. Clients file posts by the encrypted id.

### D3. Membership mirrors the lobby
The server owes a channels-group `JoinNotice` for every lobby-member device that is
not in the channels group and has a `0xF0A5`-capable KeyPackage. It reuses the
lobby's `JoinNotice` frame and the admin's add path. Unlike the lobby's first-join
rule, a lobby member that fell out of the channels group is announced again. Its
key was already verified in the lobby, the admin's device verifies its
certificate again before adding it, and channels are public. Commit authority is the
lobby's admin rule (`protocol::group_membership`, `GroupKind::Channels` treated like
`System`).

### D4. Capability gate `0xF0A5`
Version 5 cores list `0xF0A5` in KeyPackage capabilities. The group's required
capabilities name it, so OpenMLS also refuses an older leaf. The server records
`key_packages.channels_capable`, serves only capable KeyPackages for the channels
group, and rejects a channels-group Add of an uncapable leaf. An upgraded core uploads
fresh KeyPackages once (a `core_flags` entry, as `dms` did). The channels group
carries no `0xF0A3`, so a version 3 or 4 core never mistakes it for a named group.

### D5. Directory: full snapshot, admin only, monotone
`ChannelDirectory { repeated ChannelInfo }` is the whole list, sent `silent` after
each create or archive and after adds, like the named group's `GroupSettings` re-send.
Clients merge by id. Names update, archiving is final, and a missing entry is never
dropped, so a stale snapshot cannot un-archive or erase anything. A cap of 200
entries keeps a snapshot well under the 64 KiB application limit (about 60 bytes
each).

### D6. Channel chats in the client
Each channel is a row in a new client table `channels(channel_id, chat_id, name,
archived, joined)`. Its `chat_id` is negative (`-rowid`), so it never collides with a
`dm_groups` chat id (`> 0`) or the lobby (`0`). Messages, read marks and unread use
the existing `chat_id` columns. `dm_by_chat` resolves a negative id to the channels
group's row, so the send, delete and members paths work unchanged. The outbox writes
`channel_id` into the `Content` and the envelope just before it encrypts.
`receive_application` routes channels-group posts by the encrypted id. It creates an
unnamed placeholder for an unknown id until the directory names it. The channels group's
own `dm_groups` row is flagged in a side table `channels_group`, as `game_group` is,
and is hidden from `chats()`.

```mermaid
sequenceDiagram
  participant App
  participant Core
  participant Server
  App->>Core: send_message_in(#music chat)
  Core->>Core: not joined? set joined + queue SetChannelSubscription
  Core->>Core: queue in chat -n
  Core->>Core: outbox: dm_by_chat(-n) = channels group, add channel_id
  Core->>Server: Envelope{group=channels, channel_id}
  Server-->>Core: SendResult accepted
```

### D7. Subscriptions ride the prefs rail
`Prefs.SetChannelSubscription` mirrors `SetMutePref`. The connect snapshot adds
`MutePrefs.subscribed_channel_ids`, so a user's devices agree on what is joined.
The device's own flag is set at once, so the UI reacts immediately. A failed call is
retried by the engine's prefs job until it succeeds.

### D8. Unread follows from `chats()`
Unjoined channels are not in `chats()`. Totals, the badge and the notification summary
are all built from `chats()` (#169), so unjoined channels never count, with no extra
rule. `channels()` reports per-channel unread for the Channels list only.

### D9. Lobby as `#lobby`
The lobby stays its own system group and is only renamed in the UI (multi-group
delta). It shows first in the chat list and the Channels list, and has no Leave.

## Risks / Trade-offs

- [The operator learns interest metadata] → owner-approved (D2); names stay encrypted.
- [Admin offline delays adding a new device to the channels group] → same as the
  lobby today. The notice repeats on each admin connect.
- [Every device gets every channel's posts] → acceptable for a family-size server. The
  posts are queued like lobby traffic, with no wake for unsubscribed users.
- [Shared-code changes conflict with federation, multi-tenant or history-sync work] →
  channel logic is in `server/src/channels/` and `client/src/channels/`. Shared edits
  are listed in the PR.
