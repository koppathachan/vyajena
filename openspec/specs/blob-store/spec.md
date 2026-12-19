# blob-store Specification

## Purpose
TBD - created by archiving change media-blobs. Update Purpose after archive.
## Requirements
### Requirement: Blobs are opaque ciphertext
The server SHALL store every blob as the opaque bytes a device uploads and SHALL
never decode, inspect or decrypt them; a blob's content and its key SHALL never
reach the server. The server MAY see a blob's size, its group and its timing, the same
as for the group's envelopes. The server enforces this.

#### Scenario: Blob stays encrypted
- **WHEN** Alice's device uploads an image blob with `Blobs.UploadBlob`
- **THEN** the server stores the ciphertext unchanged and holds no key for it

### Requirement: Upload
A device SHALL upload a blob with `Blobs.UploadBlob`, naming the `group_id`, a
client-generated 16-byte `blob_id` and the ciphertext. The server SHALL accept it
only from a current member device of `group_id` (`PERMISSION_DENIED` otherwise),
SHALL reject ciphertext over the server's configured maximum blob size with
`INVALID_ARGUMENT` and store nothing, and SHALL answer with the blob's `expires_at`
(upload time + `protocol::blob_store::BLOB_TTL`). The configured maximum SHALL be
read from the server's config at startup and clamped to `[the image cap,
protocol::video::MAX_VIDEO_BYTES]` (video-messages: Config-driven limit); it is one
cap for every blob, because the server sees only ciphertext bytes and cannot tell a
video blob from an image blob. Upload SHALL be idempotent on `blob_id`: a re-upload
of identical bytes SHALL return the same `expires_at`, and an upload of different
bytes under a live `blob_id` SHALL be rejected with `ALREADY_EXISTS`. The server
enforces this.

#### Scenario: Member uploads a blob
- **WHEN** Bob, a member of the group, uploads a 1.5 MB ciphertext with a fresh
  `blob_id`
- **THEN** the server stores it and returns `expires_at` seven days out

#### Scenario: Non-member upload refused
- **WHEN** a device that is not a member of `group_id` calls `Blobs.UploadBlob`
- **THEN** the server rejects it with `PERMISSION_DENIED` and stores nothing

#### Scenario: Idempotent retry
- **WHEN** Bob re-uploads the identical ciphertext under the same `blob_id`
- **THEN** the server stores no second copy and returns the same `expires_at`

#### Scenario: Over the configured cap
- **WHEN** a device uploads ciphertext larger than the server's configured maximum
  blob size
- **THEN** the server rejects it with `INVALID_ARGUMENT` and stores nothing

### Requirement: Download
A device SHALL fetch a blob with `Blobs.DownloadBlob` by `group_id` and
`blob_id`, and the server SHALL return its ciphertext only to a current member
device of `group_id` (`PERMISSION_DENIED` otherwise). The server SHALL answer
`NOT_FOUND` for a blob that has expired or been deleted. The server enforces this.

#### Scenario: Member downloads a blob
- **WHEN** Carol, a member, downloads a stored `blob_id`
- **THEN** the server returns the exact ciphertext that was uploaded

#### Scenario: Expired blob
- **WHEN** a device downloads a `blob_id` whose blob has expired
- **THEN** the server answers `NOT_FOUND`

#### Scenario: Non-member download refused
- **WHEN** a device that is not a member of `group_id` calls
  `Blobs.DownloadBlob`
- **THEN** the server rejects it with `PERMISSION_DENIED`

### Requirement: Expiry and ack-delete
The server SHALL delete a blob when `protocol::blob_store::BLOB_TTL` (7 days) has
passed since its upload, or earlier once every current member device of its
group has sent `Blobs.AckBlob` for it. The uploading device SHALL count as
having acked its own blob. After deletion the server SHALL answer `NOT_FOUND` for
it. The server enforces this.

#### Scenario: All recipients ack
- **WHEN** every other member device has acked a blob Bob uploaded
- **THEN** the server deletes it before the 7 days are up

#### Scenario: Backstop expiry
- **WHEN** a member device never acks a blob and 7 days pass
- **THEN** the server deletes it and later downloads get `NOT_FOUND`

### Requirement: Pluggable storage backend
The server SHALL store blob bytes through a storage backend that stores and returns
opaque ciphertext by `blob_id` and nothing else; the MVP backend is the local
filesystem at a stable configured path. The blob metadata (id, group, size,
upload and expiry times, ack set) and all authorization, expiry and ack-delete
logic SHALL stay in the server's SQLite, independent of the backend, so swapping the
backend changes neither the wire protocol nor who may read a blob or when it
dies. The backend SHALL never hold a decryption key. The server enforces this.

#### Scenario: Backend stores opaque bytes
- **WHEN** Alice's blob is stored and later downloaded
- **THEN** the backend returns the exact ciphertext by `blob_id`, and the server
  decided membership and expiry from its own SQLite, not from the backend

### Requirement: Blob storage and graceful degradation
The server SHALL store blob bytes only through the configured storage backend, never
in the SQLite database or on the main storage, and SHALL keep the database and
keys on its main storage. When no backend is configured, or the configured
backend is unavailable (its path not mounted or not writable, or a remote store
unreachable), the server SHALL still start and serve all messaging, and SHALL answer
every `Blobs` RPC with `UNAVAILABLE`; it SHALL NOT write a blob to the main
storage. The server enforces this.

#### Scenario: Backend unavailable at start
- **WHEN** the server starts with the filesystem backend configured but its drive
  not mounted at the stable path
- **THEN** it serves text messaging and answers `Blobs` RPCs with `UNAVAILABLE`,
  writing no blob to internal storage

#### Scenario: Feature off
- **WHEN** the server runs with no blob-store backend configured
- **THEN** `Blobs.UploadBlob` and `Blobs.DownloadBlob` return `UNAVAILABLE` and
  text messaging works normally

### Requirement: Delete a blob
A device SHALL purge a stored blob with `Blobs.DeleteBlob`, naming the `group_id` and
`blob_id`. The server SHALL authorise it with the same authority as the message delete
(message-deletion: Who may delete): an admin device of the `group_id` in the lobby or a
named group, or the device that uploaded the blob in a DM. The server SHALL record the
uploading device per blob so a DM purge can be authorised, and SHALL reject an
unauthorised call with `PERMISSION_DENIED`, purging nothing. The server SHALL hold one
copy per `blob_id`, SHALL delete it, and SHALL answer `NOT_FOUND` for it thereafter. A
purged `blob_id` SHALL NOT be resurrected by restoring a database snapshot taken before the
delete: image blobs are never in a snapshot (server-deployment: Database snapshot),
so a restore brings back no blob files, and a restored metadata row whose bytes are
absent from the blob store SHALL answer `NOT_FOUND`. A deleted blob never returns to
service. A `DeleteBlob` for an expired, already-deleted or unknown blob SHALL succeed as
a no-op. The server enforces this.

#### Scenario: Admin purges a group blob
- **WHEN** the admin deletes a media message in a named group and the client calls
  `Blobs.DeleteBlob` for its `blob_id`
- **THEN** the server removes the blob, and a later `Blobs.DownloadBlob` answers
  `NOT_FOUND`

#### Scenario: Uploader purges a DM blob
- **WHEN** Alice deletes a media message she sent in her DM with Bob and her client
  calls `Blobs.DeleteBlob`
- **THEN** the server removes the one stored copy

#### Scenario: Restore does not resurrect a purged blob
- **WHEN** a blob is purged after a snapshot was taken, and that snapshot (the database,
  which carries no blob files) is later restored
- **THEN** the restored `blobs` row has no bytes behind it in the blob store, so
  `Blobs.DownloadBlob` still answers `NOT_FOUND`

#### Scenario: Unauthorised purge refused
- **WHEN** a non-admin device calls `Blobs.DeleteBlob` for a blob in a named group
- **THEN** the server rejects it with `PERMISSION_DENIED` and keeps the blob

#### Scenario: Purge of an absent blob
- **WHEN** `Blobs.DeleteBlob` names a blob that has already expired
- **THEN** the call succeeds and removes nothing

### Requirement: Upload limits
The server SHALL bound uploads beyond the size of one blob. It SHALL refuse an
upload of a new blob with `RESOURCE_EXHAUSTED`, and store nothing, when the live
blobs would then exceed `protocol::blob_store::MAX_BLOB_STORE_BYTES`, when the
uploading device already uploaded `MAX_UPLOADS_PER_DEVICE_PER_HOUR` new blobs in
the last hour, or when `MAX_CONCURRENT_UPLOADS` uploads are already in progress.
A re-upload of identical bytes (idempotent retry) SHALL NOT count against the
total or the rate. The server SHALL refuse a request larger than the service's
decode cap before buffering it: `MAX_BLOB_BYTES` plus 1 KiB for `Blobs`. The
server enforces this; a client retries `RESOURCE_EXHAUSTED` later.

#### Scenario: Store full
- **WHEN** the live blobs total `MAX_BLOB_STORE_BYTES` and Bob uploads one more
- **THEN** the server rejects it with `RESOURCE_EXHAUSTED` and stores nothing,
  and uploads work again once blobs expire

#### Scenario: Too many uploads from one device
- **WHEN** Bob's device has uploaded `MAX_UPLOADS_PER_DEVICE_PER_HOUR` new blobs
  in the last hour and uploads another
- **THEN** the server rejects it with `RESOURCE_EXHAUSTED`; Alice's device is not
  limited by Bob's count

#### Scenario: Retry does not count
- **WHEN** Bob re-uploads identical ciphertext under the same `blob_id` while his
  device is at the hourly limit
- **THEN** the server returns the same `expires_at`

#### Scenario: Too many uploads at once
- **WHEN** `MAX_CONCURRENT_UPLOADS` uploads are in progress and another arrives
- **THEN** the server rejects it with `RESOURCE_EXHAUSTED`

#### Scenario: Request far over the cap
- **WHEN** a device sends an `UploadBlob` request of 5 MiB
- **THEN** the server refuses it at decode time, before the handler runs, and
  stores nothing

