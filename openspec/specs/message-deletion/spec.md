# message-deletion Specification

## Purpose
TBD - created by archiving change remove-closed-dm. Update Purpose after archive.
## Requirements
### Requirement: Remove a closed DM
A user SHALL be able to remove a closed DM — one whose peer was removed from the
server (direct-messages: DM closed on user removal) — from their chat list. The
removal SHALL delete the DM thread and its locally stored messages from the device,
and SHALL sync to the user's own other devices so the DM leaves the chat list on all
of them (owner, 2026-11-23). It SHALL NOT notify or send a tombstone to the removed
peer, who is gone, and SHALL NOT reach any other user. It SHALL apply only to a
closed DM; an open DM SHALL be unaffected and keeps the sender-own,
reveal-able-tombstone model (Who may delete). The removal SHALL call
`Dms.RemoveClosedDm` to record the DM in the user's private server-side removed set
(Removed-conversation sync). The client enforces the local delete.

#### Scenario: Remove a dead conversation
- **WHEN** Bob was removed from the server, Alice's DM with Bob is closed, and Alice
  removes it on her phone
- **THEN** the DM thread and its stored messages are gone from Alice's phone, the DM
  leaves the chat list on Alice's other devices too, and nothing is sent to the
  removed peer or any other user

#### Scenario: Open DM is not removable this way
- **WHEN** Alice's DM with Carol is open because Carol is still a member
- **THEN** no remove affordance is offered for it; only per-message delete applies

### Requirement: Removed-conversation sync
The server SHALL keep a private per-user removed-conversation set. `Dms.RemoveClosedDm`
SHALL add a closed conversation's `group_id` to the caller's user's set, idempotently.
It SHALL be accepted for a closed DM only from a device of a user that was a member
of that DM, and for any closed named group (whose members the server no longer
holds; the id only enters the caller's own set). It SHALL reject the lobby, the
channels group, a game group, an open conversation, an unknown id and another
user's DM with `PERMISSION_DENIED`. On connect the server SHALL
deliver that user's set to each of their devices as
`ServerFrame.conversation_removed{group_id}` entries, and each device SHALL remove the
named closed DM or closed named group locally. The server SHALL store only the
conversation ids, never message content or history, and SHALL expose a user's set
to that user's own devices alone. The server enforces this.

#### Scenario: Removal reaches the other device
- **WHEN** Alice removes a closed DM on her phone and her tablet later connects
- **THEN** the server sends the tablet `conversation_removed` for that `group_id` and
  the tablet removes the DM locally

#### Scenario: Only your own set
- **WHEN** Bob's device connects
- **THEN** it never receives Alice's removed set and cannot write to it

#### Scenario: Idempotent removal
- **WHEN** `Dms.RemoveClosedDm` names a conversation already in the user's removed set
- **THEN** the set is unchanged and the call succeeds

#### Scenario: Only a closed conversation of the caller
- **WHEN** Alice's device calls `Dms.RemoveClosedDm` for an open DM, for the lobby,
  for an open named group, or for Bob and Carol's closed DM
- **THEN** the server rejects it with `PERMISSION_DENIED` and Alice's set is unchanged

#### Scenario: A closed named group is accepted
- **WHEN** Alice's device calls `Dms.RemoveClosedDm` for the closed group "Weekend"
- **THEN** the call succeeds and "Weekend" is in Alice's set

#### Scenario: A frame never removes an open chat
- **WHEN** a device receives `conversation_removed` for a chat it still has open
- **THEN** it ignores the frame and keeps the chat

### Requirement: Who may delete
A delete SHALL be a `Content.Delete` body naming the target message's original
sender device and `msg_id`, carried in an `APPLICATION` envelope whose
`Envelope.deletes` names the same target. In the lobby and named groups only an
admin device SHALL delete a message — text or media (moderation); a regular member
SHALL NOT delete even their own message in a group. In a DM only the target's
original sender SHALL delete it, and the admin SHALL have no power. The server SHALL
authorise the delete from the authenticated sending device and reject an
unauthorised one with `REJECTION_REASON_POLICY_VIOLATION`, dropping nothing. A
client SHALL apply a received `Content.Delete` only when the delete's MLS sender is
so authorised, and SHALL ignore it otherwise. The server and the client both enforce
this.

#### Scenario: Admin deletes a message in a group
- **WHEN** the admin's device deletes Bob's message in a named group
- **THEN** the server accepts it and clients show "This message was deleted by the
  admin"

#### Scenario: Member cannot delete in a group, even their own
- **WHEN** Bob's device sends a delete for a message Bob sent in the lobby
- **THEN** the server rejects it with `REJECTION_REASON_POLICY_VIOLATION` and clients
  ignore it

#### Scenario: Sender deletes their own DM message
- **WHEN** Alice sends a delete for a message she sent in her DM with Bob
- **THEN** the server accepts it and Bob's client shows a tombstone in its place

#### Scenario: No one else deletes in a DM
- **WHEN** a delete for a message in the Alice–Bob DM arrives from any device other
  than the message's own sender
- **THEN** the server rejects it with `REJECTION_REASON_POLICY_VIOLATION` and clients
  ignore it

### Requirement: Tombstone, not erasure
A honoured delete SHALL leave the message in place as a tombstone, never erase it
from history. Clients SHALL show "This message was deleted" (and "by the admin" when
an admin device deleted another user's message) in the message's position, keeping
its order and any reply thread. A delete is final in every chat, DMs included: the
target's plaintext SHALL be dropped (replaced by the `Delete` body) so there is
nothing to reveal anywhere. The delete SHALL be a durable message like any other; a
client that predates the `Delete` body SHALL show the unknown-body placeholder
(message-content: Inner content format). The client enforces this.

#### Scenario: Deleted message keeps its place
- **WHEN** Alice deletes a message between two others
- **THEN** clients show a "This message was deleted" row in the same position, with
  the surrounding messages unmoved

#### Scenario: A DM delete is final
- **WHEN** Alice deletes a message she sent Bob in their DM
- **THEN** Bob sees a tombstone in its place with no reveal, and the original plaintext
  is gone

#### Scenario: Old app sees a delete
- **WHEN** a client that predates the `Delete` body receives one
- **THEN** it shows the "needs a newer app version" placeholder and does not fail

### Requirement: Deleting media and replies
Deleting a media message SHALL send the `Delete` body, SHALL immediately purge the
stored blob with `Blobs.DeleteBlob` (blob-store: Delete a blob), which removes the one
stored copy, and SHALL cause every honest client that holds the blob's plaintext to
erase it from its media cache (Deleted media leaves no readable local copy). The server
SHALL authorise the purge as it authorises the message delete (an admin of the blob's
group, or the uploader in a DM). A message SHALL be deletable whether or not its blob
still exists; a purge of an absent blob SHALL be a safe no-op. A device that holds the
delete SHALL show any reply that quotes the deleted message with a "deleted message"
quote in place of the stored snapshot. The server authorises and purges the server
copy; the client erases its local copy.

#### Scenario: Delete an image purges the blob and the local copy
- **WHEN** an authorised device deletes an image message
- **THEN** clients show a tombstone, the server purges the blob at once via
  `Blobs.DeleteBlob`, and each client that cached the picture erases its plaintext

#### Scenario: Delete after the blob expired
- **WHEN** a media message whose blob the server already deleted is deleted
- **THEN** the delete is accepted, the `Blobs.DeleteBlob` purge is a no-op, clients
  show a tombstone, and any cached plaintext is still erased

#### Scenario: Reply to a deleted message
- **WHEN** Bob replied quoting Alice's message and Alice then deletes it
- **THEN** a device holding the delete shows Bob's reply with a "deleted message" quote

### Requirement: Deleted media leaves no readable local copy
After a honoured media delete, an honest client SHALL hold no readable copy of the
deleted picture, in every chat including a DM: the decrypted plaintext SHALL be erased
from the media cache so the app can no longer show it as a normal image. The client MAY
keep the message's ThumbHash placeholder (message-content), which lives in the message
and not the blob, to render under the tombstone. This guarantee SHALL be stated as
covering the server copy and honest clients only: a client the user does not control may
retain the bytes, and plaintext already decrypted on a device cannot be reclaimed by any
protocol means (forward secrecy protects future epoch keys, not past plaintext). The
client enforces the local wipe; the server enforces the server-copy purge (blob-store:
Delete a blob).

#### Scenario: Receiver cannot re-view a deleted image
- **WHEN** Bob has opened an image in a named group and the sender deletes it
- **THEN** Bob's media cache holds no plaintext for that `blob_id` and the app shows a
  "sender deleted this" tombstone, not the image

#### Scenario: A DM image is erased too
- **WHEN** Alice deletes an image she sent Bob in their DM
- **THEN** Bob's media cache holds no plaintext for it and the tombstone offers no
  reveal — a delete is final in a DM as in a group

#### Scenario: Guarantee boundary is honest
- **WHEN** the image is deleted
- **THEN** the server copy is purged and honest clients wipe their local copy, but a
  modified client may still hold the bytes it already decrypted — this is not claimed
  to be prevented

### Requirement: Remove a closed group
A user SHALL be able to remove a closed named group (Admin.CloseGroup) from their
chat list, as for a closed DM, by swiping its row or from its long-press menu (which
offers the same for a closed DM): after a confirmation, the group and its locally
stored messages SHALL be deleted from the device, and the removal SHALL sync to
the user's own other devices through `Dms.RemoveClosedDm` (Removed-conversation
sync). Nothing SHALL be sent to any other user. An open group, the lobby, the
channels group and a game group SHALL NOT be removable this way. If the server
call fails, nothing SHALL be deleted. The client enforces the local delete.

#### Scenario: Remove a closed group
- **WHEN** the admin closed "Weekend" and Alice removes it on her phone
- **THEN** "Weekend" and its messages are gone from Alice's phone, and from her
  tablet once it connects

#### Scenario: Open group is not removable
- **WHEN** "Weekend" is open
- **THEN** its row offers no remove swipe and its long-press menu no Remove

