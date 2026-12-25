# Design: pet-reactions

```mermaid
flowchart LR
  A[Long-press] --> P[Pick a pose] --> C["Content{reaction}"]
  C -->|encrypted, silent| S[Server] --> D[Other devices]
  D --> T[(reactions, by target)] --> M[Pets under the message]
```

## D1. The reactor's own pet, never its mood
The wire carries only the pose. The receiver draws it with the species from the reactor's
stored `Profile`. Species and name are already visible to every member with sharing off
(`pet-optin-sharing` D4), so nothing new is revealed. The pose is the user's choice and says
nothing about the live pet: the picker always offers all seven, whatever the pet's state,
and a dead pet still reacts. If a pet dies and another species is picked, old reactions show
the new species.

## D2. Poses are a set of their own
`ReactionPose` is separate from `PetAnimation`, which is the pet's derived state and never
includes Love.

| Pose | Art (first frame) |
|---|---|
| Love | new: the happy pet with a heart in place of the sparkle |
| Yay | happy |
| Haha | overfed |
| Aww | hungry (the frame without the food bubble) |
| Hmm | weak |
| Argh | critical |
| Zzz | sleeping |

Reactions are drawn still. A chat full of moving sprites would distract, and the second
frame of "hungry" shows a food bowl, which is not what Aww means. The heart uses the
palette's existing mouth red, so the palettes stay as they are.

## D3. A field beside the body, so older apps stay quiet
A new `oneof` body would show older apps a "needs a newer version" line, count it as unread
and raise an in-app alert, once per reaction. `Content.reaction` is therefore field 21,
outside the `oneof`, and the sender sets the body to an empty `ChannelDirectory`. An older
app files that as state: outside the channels group and from non-admins it is ignored, and
from an admin an empty directory changes nothing, because entries a directory leaves out
are kept. A new app looks at `reaction` first and never treats such a content as a
directory. Once every supported app knows the field, a later change can drop the empty body.

Rejected: raising the minimum app version. It would lock people out over a small feature.

## D4. What the server sees
The envelope is `silent`, which the server already handles: queued and delivered, never
pushed. It is padded like any message, so it looks like a profile update. The server learns
that a device sent a small silent message in a group at a time. It does not learn that it is
a reaction, to which message, or which pose. In the channels group `Envelope.channel_id` is
left empty, which is allowed for silent envelopes, so the channel is not revealed either.

## D5. Reactions are kept by target, and the newest wins
The core keeps the reaction's message row (for sending, retry and duplicate checks) and a
`reactions` row that names the target by sender device and `msg_id`. The order of arrival
does not matter: a reaction whose target is missing is kept and shows if the target comes
later. For each user and target the row with the highest `server_seq` counts, across that
user's devices; an own reaction still being sent counts as newest, and a failed one does
not count, so the picture goes back to what the others see. Removing is a reaction with
`REACTION_POSE_UNSPECIFIED`.

A pose from a later version is kept and not drawn, so it appears after an update.

## D6. Deleting
When a message is deleted its reactions are dropped, and one that arrives later is not
shown. Reactions go with a removed chat.

## D7. New devices and updates
The history a user's own device sends to a new device includes the reactions that count.
An older app stored the reactions it got as undecoded state, so the migration reads those
rows once and they appear after the update.

## D8. In the app
The long-press sheet opens with the seven poses in the user's own pet. Under a message
the same pose from the same species is one pet with a count, as in Slack, up to five groups,
oldest first, then "+N" people. The owner asked for the grouping and for no background after
trying it: a box per person read as a row of white tiles. The user's own group has a thin
outline, and takes the last place when it came sixth or later, or picking a pose on a busy
message would show nothing. Pose names are the app's own text; people's names stay as typed
in Bouncy Balls. If a reactor's species is not known yet, a paw icon stands in.
