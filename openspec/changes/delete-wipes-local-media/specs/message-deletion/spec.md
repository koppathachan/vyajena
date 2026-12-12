## ADDED Requirements

### Requirement: Deleted media leaves no readable local copy
After a honoured media delete, an honest client SHALL hold no readable copy of the
deleted picture: the decrypted plaintext SHALL be erased from the media cache so the
app can no longer show it as a normal image. The client MAY keep the message's
ThumbHash placeholder (message-content), which lives in the message and not the blob,
to render under the tombstone. This guarantee SHALL be stated as covering the server
copy and honest clients only: a client the user does not control may retain the bytes,
and plaintext already decrypted on a device cannot be reclaimed by any protocol means
(forward secrecy protects future epoch keys, not past plaintext). The client enforces
the local wipe; the server enforces the server-copy purge (blob-store: Delete a blob).

#### Scenario: Receiver cannot re-view a deleted image
- **WHEN** Bob has opened an image in a named group and the sender deletes it
- **THEN** Bob's media cache holds no plaintext for that `blob_id` and the app shows a
  "sender deleted this" tombstone over the ThumbHash, not the image

#### Scenario: Guarantee boundary is honest
- **WHEN** the image is deleted
- **THEN** the server copy is purged and honest clients wipe their local copy, but a
  modified client may still hold the bytes it already decrypted — this is not claimed
  to be prevented

## MODIFIED Requirements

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

### Requirement: Receiver may reveal in a DM
In a DM, a device that still holds the original of a deleted message SHALL show the
tombstone with a Reveal affordance that shows the original it kept; the message is
hidden by default and the receiver chooses whether to look. For deleted media in a DM
the kept picture SHALL be held behind this Reveal gate rather than erased, so the
default view shows only the tombstone and the picture is shown solely when the receiver
reveals it; this is the one case where a deleted picture's plaintext is kept on an
honest client (Deleted media leaves no readable local copy applies in the lobby and
named groups, where there is no reveal and the plaintext is erased). In the lobby and
named groups a tombstone SHALL offer no reveal. A device that never received the
original SHALL show the tombstone with nothing to reveal. The client enforces this.

#### Scenario: Bob reveals a deleted DM image
- **WHEN** Alice deletes a DM image Bob's phone already received, and Bob taps Reveal
- **THEN** Bob's phone shows the picture it kept behind the gate, which was not shown
  by default

#### Scenario: No reveal in a group
- **WHEN** an image is deleted in a named group
- **THEN** the tombstone offers no reveal and the cached plaintext is erased on every
  device

#### Scenario: Nothing to reveal
- **WHEN** Carol was offline, the message was deleted before delivery, and Carol
  reconnects
- **THEN** Carol's phone shows the tombstone and offers no reveal
