## ADDED Requirements

### Requirement: Deleted media is wiped from the cache
When the core applies a `Delete` for a media message, it SHALL remove the blob's
plaintext from the media cache (the LRU entry keyed by `blob_id`) and SHALL mark the
message deleted, a state distinct from expired (Expired media): a deleted image SHALL
never be re-fetched or re-shown, whereas an expired one keeps its ThumbHash and a
sender may resend. The core SHALL erase the plaintext outright in every chat, a DM as
much as the lobby and named groups — a delete is final (message-deletion: Tombstone,
not erasure). The per-blob key stays with the message as before but SHALL be useless
once the server copy is purged. The core enforces this.

#### Scenario: Cache entry gone after delete
- **WHEN** the core applies a `Delete` for an image Bob had cached in a named group
- **THEN** the cache holds no plaintext for that `blob_id`, the message is marked
  deleted, and the core never re-downloads it

#### Scenario: Deleted is not expired
- **WHEN** an image message is deleted
- **THEN** the core reports it as deleted (a tombstone), not as expired, and no resend
  is offered

#### Scenario: A DM image is erased too
- **WHEN** a DM image Bob received is deleted
- **THEN** the cache holds no plaintext for that `blob_id` and the tombstone offers no
  reveal
