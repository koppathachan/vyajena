## ADDED Requirements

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

## MODIFIED Requirements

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

## REMOVED Requirements

### Requirement: Receiver may reveal in a DM
**Reason**: The owner found the DM Reveal affordance confusing and asked that a delete
be final everywhere: a deleted message — text or image — shows only the tombstone, in a
DM as in the lobby and named groups. Keeping an original the receiver can un-hide
undercuts "deleted means deleted" and is the one case that kept a decrypted picture on
an honest device. Removing it also makes DMs behave exactly like groups (content
replaced by the `Delete` body, media cache erased), dropping the whole DM special-case.
**Migration**: None. Clients drop the Reveal affordance and the kept original; a DM
delete now replaces the target's plaintext like a group delete, so there is nothing to
reveal. The behaviour is covered by `Tombstone, not erasure` (a delete is final in
every chat) and `Deleted media leaves no readable local copy`.
