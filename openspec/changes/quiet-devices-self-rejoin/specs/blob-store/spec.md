## MODIFIED Requirements

### Requirement: Expiry and ack-delete
The server SHALL delete a blob when `protocol::blob_store::BLOB_TTL` (30 days) has
passed since its upload, or earlier once every current member device of its group, not
counting paused ones, has sent `Blobs.AckBlob` for it. The uploading device SHALL count
as having acked its own blob. After deletion the server SHALL answer `NOT_FOUND` for it.
The server enforces this.

#### Scenario: All recipients ack
- **WHEN** every other member device has acked a blob Bob uploaded
- **THEN** the server deletes it before the 30 days are up

#### Scenario: Backstop expiry
- **WHEN** a member device never acks a blob and 30 days pass
- **THEN** the server deletes it and later downloads get `NOT_FOUND`
