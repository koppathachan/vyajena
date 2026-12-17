# client-runtime Specification

## Purpose
TBD - created by archiving change client-core. Update Purpose after archive.
## Requirements
### Requirement: Key storage
The core SHALL keep the user identity key, the device auth key and the MLS
signature key only in a key store: the OS keychain on desktop (macOS Keychain,
Linux Secret Service, Windows Credential Manager), Android Keystore or iOS
Keychain on phones. Only when the user explicitly opts in on a machine without
a keychain SHALL it use a key file with mode 0600. It SHALL never write these
keys to SQLite, logs or any other file. OpenMLS group state (epoch secrets, leaf
encryption keys, the secret tree) SHALL be stored in SQLite only encrypted with a
storage key that itself lives in the key store; messages stay unencrypted.

#### Scenario: Copied database
- **WHEN** someone copies Alice's SQLite file but not her key store
- **THEN** they can read her stored messages but cannot read her MLS group state,
  so they cannot decrypt new group traffic

#### Scenario: Laptop with a keychain
- **WHEN** Alice registers from her laptop's terminal client
- **THEN** her identity, auth and MLS signature keys are in the macOS Keychain and
  appear in no file or database row

#### Scenario: Headless machine without opt-in
- **WHEN** the core starts on a machine with no keychain and no file opt-in
- **THEN** it refuses to create keys and tells the user how to opt in

### Requirement: Local message store
The core SHALL store messages in a local SQLite database. It SHALL store the
plaintext of a message the user sends before sending it, because the sender
cannot decrypt its own ciphertext, and SHALL store each received message before
acknowledging it to the server.

The core SHALL read the database's pages without memory mapping (`PRAGMA mmap_size
= 0`), so that a read goes through ordinary file I/O. Where the operating system
makes the database file temporarily unreadable — iOS Data Protection evicts an
`NSFileProtectionComplete` file a few seconds after the device locks (app-ui: Data
on the phone) — such a read SHALL fail with a recoverable I/O error that the core
logs as a transient skip and retries, never a fault that crashes the process. The
WAL `-shm` wal-index, which SQLite memory-maps and which holds no message content,
SHALL be kept readable while the device is locked (app-ui: Data on the phone) so
its page-in does not fault; the core SHALL ensure this each time it opens the
database.

The reads the app makes to show the chat list — the chats with their unread
counts and newest-message times, a chat's newest messages, and a user's profile
and display name — SHALL be served from a read-only connection inside one read
transaction, so they see a consistent view of the last committed state and
neither wait for nor block the core's own writes; a read made inside a write
transaction SHALL still see that transaction's uncommitted writes. Finding a
chat's newest-message time, its unread count and its newest messages SHALL use
an index and SHALL NOT read every message of the chat.

#### Scenario: Own message survives a crash
- **WHEN** Alice sends "hi" and her laptop crashes before `Accepted` arrives
- **THEN** after restart "hi" is in her history marked as sending, and the core
  resends it with the same `msg_id`

#### Scenario: Crash before ack
- **WHEN** Bob's core crashes after storing a received message but before acking
- **THEN** the server redelivers it and Bob sees it once

#### Scenario: A read while the device is locked fails softly
- **WHEN** the core's periodic background work reads the database while the
  operating system has made the database file unreadable (the iOS device has
  locked its `NSFileProtectionComplete` storage)
- **THEN** the read returns a recoverable I/O error that the core logs as a
  transient skip, the process does not crash, and the read succeeds on a later tick
  once the device is unlocked

#### Scenario: The chat list does not wait for catch-up
- **WHEN** Alice opens the app and her core is storing a batch of caught-up
  messages inside a write transaction
- **THEN** the chat list's reads return at once with the messages committed so
  far, and the list refreshes when the batch commits

#### Scenario: A big chat costs the list no more than a small one
- **WHEN** Alice's lobby holds tens of thousands of messages and the chat list
  reads its newest-message time, unread count and newest message
- **THEN** each read is answered from an index without reading the chat's other
  messages

### Requirement: Connection lifecycle
The core SHALL connect to the relay address from the invite, accept the server only
by its pinned TLS key, authenticate with its device auth key, renew its session
token before it expires, keep one `Connect` stream open with heartbeats, and
reconnect with backoff when the connection drops. On reconnect the core SHALL
reuse its current session token, when it still has it and the token is not yet
due for renewal, to open the `Connect` stream directly without calling
`Devices.GetChallenge` or `Devices.Authenticate`; it SHALL fall back to the full
challenge/auth handshake when it has no such token or the server rejects the token on
the stream with `UNAUTHENTICATED`. When told the network is back
(`reconnect_now`), the core SHALL skip its current backoff wait. When the server
answers `Authenticate` or the stream with `PERMISSION_DENIED`, the core SHALL emit
`Removed` once and stop connecting.

#### Scenario: Wrong pin
- **WHEN** the server presents a TLS key that does not match the invite's pin
- **THEN** the core does not connect and reports a server identity error to the UI

#### Scenario: Network drop
- **WHEN** Bob's laptop loses the network for a minute
- **THEN** the core reconnects on its own and catches up in order

#### Scenario: Relay without a tunnel
- **WHEN** the server's tunnel is down, so the relay refuses Bob's TCP connection on
  443 or accepts it and closes it at once, and Alice sends a message meanwhile
- **THEN** Bob's core treats it as a network drop, keeps retrying with backoff,
  and once the tunnel is back connects with the same pin and receives Alice's
  message

#### Scenario: Reconnect now
- **WHEN** Bob's core is waiting 30 seconds before its next retry and the app
  calls `reconnect_now`
- **THEN** the core connects at once; a call while connected does nothing

#### Scenario: Reused token on reconnect
- **WHEN** Bob's stream drops while his session token is still valid and not yet
  due for renewal, and his core reconnects
- **THEN** the core opens the new `Connect` stream with the same token, the server
  issues no new session, and no `GetChallenge` or `Authenticate` is sent

#### Scenario: Full handshake when the token is due for renewal
- **WHEN** Bob's stream drops and his session token is at or past its renewal
  point, and his core reconnects
- **THEN** the core runs the full challenge/auth handshake and the server issues a
  fresh session token

#### Scenario: Fallback when the server rejects the token
- **WHEN** Bob's core reconnects and reuses a token it still believes valid but
  the server no longer holds, so the stream open is refused with `UNAUTHENTICATED`
- **THEN** the core runs the full challenge/auth handshake on the same attempt
  and connects

#### Scenario: Revoked device
- **WHEN** the admin removes Bob and Bob's phone gets `PERMISSION_DENIED` from
  `Devices.Authenticate`
- **THEN** the core emits `Removed`, stops retrying, and Bob's history stays
  readable

### Requirement: Send status
The core SHALL report each sent message as sending until the server accepts it, then
as accepted. On `STALE_EPOCH` or a reconnect it SHALL process pending commits,
re-encrypt and resend with the same `msg_id`; on any other rejection it SHALL report
the message as failed with the reason. A message held behind the group's epoch
SHALL NOT remain silently sending once the device is known to be stuck out of epoch
sync (group-membership: Orphaned device self-recovery): the core SHALL then surface
the message's chat as out of sync (app-ui: Out-of-sync re-sync affordance), keeping
the message and its `msg_id` so it is sent once the device re-syncs — a distinct
recoverable state, not reported as failed (its text is not lost) and not left an
indefinite silent hourglass. A message the core cannot send now (it cannot be
encrypted in its group, its group is behind or stalled, its blob is not uploaded)
SHALL hold only the later messages of its own chat; the core SHALL go on sending in
every other chat.

#### Scenario: Message sent across a commit
- **WHEN** Alice's message is rejected with `STALE_EPOCH` because the admin just
  added Carol
- **THEN** the core applies the commit, resends the message in the new epoch, and
  Alice sees it go from sending to accepted

#### Scenario: Message typed while removed for inactivity
- **WHEN** Bob sends "back" while his laptop is removed for inactivity
- **THEN** it stays sending, and after the re-add the core sends it in the new
  epoch with the same `msg_id` and Bob sees it go to accepted

#### Scenario: Held message never silently stuck forever
- **WHEN** Bob's phone is wedged out of epoch sync and cannot be re-added (no
  re-adder online, or the re-add daily limit reached), with "hi" still held
- **THEN** the core surfaces the chat as out of sync so the app shows a re-sync
  action, "hi" is kept with its `msg_id` for sending after re-sync, and it is not
  left an indefinite silent sending nor reported as failed

#### Scenario: One broken chat does not hold the others
- **WHEN** Bob's phone cannot encrypt in his DM with Alice, where "hi Alice" is the
  oldest message waiting, and Bob then sends "hi all" in the lobby
- **THEN** "hi all" goes to accepted, and "hi Alice" stays held in its own chat,
  shown as out of sync

### Requirement: Events in order
The core SHALL deliver events to the UI in `server_seq` order through one event
stream: received messages, profile and group-setting changes (with who changed
the group settings), gap notices, removal and rejoin notices, membership changes
(devices added and removed, and the committer's user), the removed-device event,
and identity-key-changed warnings.

#### Scenario: Back from holiday
- **WHEN** Bob's laptop returns after 10 days and is re-added
- **THEN** the UI gets a removed-for-inactivity event with the time messages stop,
  then the messages from after the re-add, in order

#### Scenario: Tablet added
- **WHEN** Bob's phone commits the Add of Bob's tablet
- **THEN** every member's core emits `MembersChanged` with the tablet in `added`
  and `bob@chat` as the committer's user

### Requirement: Image encode pipeline
The core SHALL own every image transform: given a picked image's raw bytes it
SHALL decode it, apply its EXIF orientation and then drop all metadata (EXIF,
GPS included), downscale so the long edge is at most
`protocol::blob_store::MAX_IMAGE_EDGE` (2048) without upscaling, and encode WebP
at `protocol::blob_store::WEBP_QUALITY` (~80) within
`protocol::blob_store::MAX_IMAGE_BYTES` (2 MB), lowering quality and then size
before refusing. WebP SHALL be the only output. An animated input SHALL be
reduced to its first frame; an input the core cannot decode SHALL be refused with
a clear error. The core SHALL also accept a straight-alpha RGBA subject cutout from
a `SegmentationSource` (photo-sticker: Segmentation seam and RGBA contract) and
encode it as WebP **preserving its alpha channel** (a transparent background), never
compositing it onto an opaque fill, within the same size cap; for an opaque photo
the output stays opaque as before. The core SHALL compute the ThumbHash and record
the WebP `width`/`height`. Dart SHALL never transform image pixels for the wire. The
core enforces this.

#### Scenario: Photo is transcoded
- **WHEN** Alice picks a 4000×3000 JPEG with GPS EXIF
- **THEN** the core sends a WebP at most 2048 px on the long edge, at quality
  ~80, under 2 MB, with no EXIF, shown upright

#### Scenario: Undecodable input
- **WHEN** Alice picks a file the core cannot decode as an image
- **THEN** the core refuses it with an error and sends nothing

#### Scenario: Cutout keeps its transparency
- **WHEN** the core encodes an RGBA subject cutout into a sticker
- **THEN** the output WebP keeps the alpha channel so the background is transparent,
  within the same 2 MB cap, with its ThumbHash computed

### Requirement: Blob crypto and send order
The core SHALL encrypt each image's WebP with a fresh
`protocol::blob_store::BLOB_KEY_LEN` (32) byte key under XChaCha20-Poly1305, with
a fresh `protocol::blob_store::BLOB_ID_LEN` (16) byte `blob_id` as additional
authenticated data, reusing neither key nor id across sends (no dedup). It SHALL
derive the nonce from the key and the `blob_id`, so a retried upload is
byte-identical. When the user sends an image the core SHALL keep its WebP in the
device media cache and store the message, waiting for its blob, at once and
whether or not it is connected, like a text message. When the outbox reaches the
message with a connection the core SHALL upload the blob (idempotent on
`blob_id`) first and send the `APPLICATION` envelope only after the server accepted
the blob, keeping the chat's later messages behind it until then. It SHALL try
again an upload that failed in a way that can pass (the server's blob store
unavailable, an expired session, the network), SHALL fail the message with a
reason when the server refuses the blob for good or the picture is no longer in the
cache, and SHALL fail a message still waiting `protocol::blob_store::BLOB_TTL`
after it was written. A resend of the stored message SHALL reuse the same
`msg_id`. The core enforces this.

#### Scenario: Upload precedes the message
- **WHEN** Alice sends an image while connected
- **THEN** the core uploads the blob and, only after `Blobs.UploadBlob` is
  accepted, sends the `Content{Image}` envelope

#### Scenario: Sent offline
- **WHEN** Alice sends an image, then the text "and a line after it", while her
  device is not connected
- **THEN** both are stored as sending at once with no error; when she is back
  online the blob uploads, then the image goes out, then the text, in that order

#### Scenario: Crash while queued
- **WHEN** Alice's phone restarts with a queued image not yet sent
- **THEN** the image is still queued, its blob uploads and it goes out once

#### Scenario: Crash after the upload
- **WHEN** Alice's phone crashes after the blob upload but before `Accepted`
- **THEN** after restart the envelope resends under the same `msg_id` and the
  blob is not uploaded again

#### Scenario: The server's drive is away
- **WHEN** Alice sends an image while the server's blob store answers `UNAVAILABLE`
- **THEN** nothing is sent for it, it stays sending, and it goes out after the
  blob store is back

#### Scenario: The picture was cleared
- **WHEN** the media cache is cleared while an image waits to be sent
- **THEN** the image fails with "the picture is no longer on this device",
  nothing is uploaded, and the text queued behind it is sent

#### Scenario: Waited too long
- **WHEN** an image has waited seven days in the outbox
- **THEN** it fails with "the picture could not be sent in time" and nothing is
  uploaded

### Requirement: Image download and cache
On the user opening an image the core SHALL call `Blobs.DownloadBlob`, decrypt
with the `blob_key` (checking the `blob_id` AAD), decode the WebP, cache the
plaintext keyed by `blob_id`, and then `Blobs.AckBlob`. The media cache SHALL be
separate from the SQLite message store, protected by OS file-based encryption,
excluded from OS backup, and bounded by an LRU size cap; an evicted received
image SHALL be re-fetchable within `BLOB_TTL`. The per-blob key SHALL stay with
the message, never in the cache. The core enforces this.

#### Scenario: Open and cache
- **WHEN** Bob taps an image for the first time
- **THEN** the core downloads and decrypts the blob, caches the WebP, shows it,
  and acks the blob

#### Scenario: Re-open after eviction
- **WHEN** an image was evicted from the cache and Bob opens it again within 7
  days
- **THEN** the core re-downloads and re-decrypts it from the blob store

### Requirement: Expired media
When `Blobs.DownloadBlob` answers `NOT_FOUND`, the core SHALL mark that image
message expired, report it as expired from then on without asking the server again,
and SHALL keep showing its ThumbHash placeholder, which lives in the message,
not the blob. The core that sent an image, which keeps its plaintext in the media
cache, SHALL resend it on request as a new message with a fresh `blob_id`, key and
`msg_id`; it SHALL refuse to resend a message another device sent, or one whose
picture is no longer in its cache. The core enforces this.

#### Scenario: Receiver opens an expired image
- **WHEN** Bob opens an image whose blob the server has deleted
- **THEN** the core reports it expired and the blur stays visible

#### Scenario: Sender can resend
- **WHEN** Alice's image has expired on the server and she still has it cached
- **THEN** her core can resend it as a new image with a new blob

### Requirement: Reply lookup
The core SHALL send a reply only to a stored chat message, building the
`ReplyTo` from that message's sender device, `msg_id` and text. For each
message it reports, the core SHALL report the reply's quote and replied-to
user, and the local id of the original when it has the original stored.

#### Scenario: Original on the device
- **WHEN** Alice's phone has Bob's "dinner at 8?" and receives Carol's reply to
  it
- **THEN** the core reports the reply with the quote, `bob@chat` as the
  replied-to user and the local id of "dinner at 8?"

#### Scenario: Original missing
- **WHEN** a reply arrives whose original this device never stored
- **THEN** the core reports the quote and replied-to user with no original id

#### Scenario: Reply to an unknown id
- **WHEN** the app asks to reply to a local id that is not a stored chat
  message
- **THEN** the core refuses and stores nothing

### Requirement: Unseen mentions
The core SHALL store, with each received message that mentions this device's
user or `everyone`, that the mention is unseen; SHALL list the unseen ones in
chat order; and SHALL mark one seen when the app says so. Messages from this
user's own devices SHALL never be unseen mentions.

#### Scenario: Mention survives a restart
- **WHEN** Bob's phone receives "@Bob look" and the app is killed before Bob
  saw it
- **THEN** after a restart the core still lists it as an unseen mention

#### Scenario: Seen once
- **WHEN** the app marks that mention seen
- **THEN** the core no longer lists it, also after a restart

### Requirement: Logout clears local state and returns to first-run
The core SHALL expose a `logout()` that signs this device out locally: when the
device is still connected it SHALL best-effort self-revoke by calling
`Devices.RevokeDevice` for its own device id, and then — whatever that call's
outcome and whether or not it was connected — it SHALL clear this device's keys
from the OS key store and delete its sealed OpenMLS/SQLite store, and return the
app to first-run / onboarding, reusing the local wipe of
`account-deletion: The initiating device wipes itself on success`. `logout()`
SHALL NOT call `Devices.DeleteAccount` and SHALL NOT delete the account on the
server. The client performs the wipe locally; the self-revoke is enforced by the
server. A failed or skipped self-revoke SHALL NOT prevent the local wipe.

#### Scenario: Linked device logs out while connected
- **WHEN** Alice's tablet (a linked device) calls `logout()` while its stream is open
- **THEN** the core calls `Devices.RevokeDevice` for the tablet's own device id, then wipes the tablet's keys and sealed store and returns it to onboarding

#### Scenario: Logout while offline still wipes
- **WHEN** Alice's tablet calls `logout()` with no connection to the server
- **THEN** the core skips the self-revoke, wipes local keys and the sealed store, and returns the tablet to onboarding

#### Scenario: Logout is not account deletion
- **WHEN** Alice's tablet logs out
- **THEN** the core sends no `Devices.DeleteAccount`, Alice's account and her other devices are untouched, and the tablet can rejoin later by linking from another of Alice's devices

#### Scenario: Self-revoke failure does not block the wipe
- **WHEN** Alice's tablet calls `logout()` and the `Devices.RevokeDevice` call fails or times out
- **THEN** the core still wipes local keys and the sealed store and returns the tablet to onboarding

### Requirement: Unsent messages query
The core SHALL tell its caller whether any of this device's own messages is still
sending, meaning stored locally and not yet accepted or failed by the server. Messages
the server accepted or rejected SHALL NOT count. The core enforces this; the app
uses it to decide whether to keep the core running when it goes to the background.

#### Scenario: Message waiting to send
- **WHEN** Bob sends a message while his phone has no connection
- **THEN** the query says a message is unsent, and after the server accepts it
  the query says none is

#### Scenario: Nothing waiting
- **WHEN** every message Bob sent was accepted or failed
- **THEN** the query says none is unsent

### Requirement: One running core per database
The core SHALL run at most one engine on a device's database at a time. When
`Client::start` is called on a data folder that has a running engine of another
`Client` in the same process, the core SHALL stop that engine and wait until it has
stopped before the new engine opens a connection. When another process holds the
data folder's engine lock, `Client::start` SHALL fail with `ClientError::CoreBusy`
and start nothing. The lock SHALL be released when the engine stops, is dropped or
its process ends. The client enforces this.

#### Scenario: A leftover wake core is replaced
- **WHEN** Bob's Android phone still runs the core a headless push wake started, and
  Bob opens the app, which starts its own core on the same database
- **THEN** the wake's engine is stopped before the app's engine connects, only one
  `Connect` stream for Bob's phone is ever open, and Bob's groups stay in sync

#### Scenario: A second process is refused
- **WHEN** a second desktop app instance starts the core on a data folder whose
  engine lock another process holds
- **THEN** `Client::start` fails with `ClientError::CoreBusy` and the running
  instance's engine is untouched

### Requirement: No commit is skipped
The core SHALL NOT process, record or acknowledge any envelope of a group past a
`COMMIT` it has not applied. When applying another member's commit, or merging its
own commit the server accepted, fails for a reason other than a refused check (for
example a store error), the core SHALL leave that group's `processed_seq` and
acknowledgement where they were and drop the connection, so the server delivers the
commit again after the reconnect. After
`MAX_COMMIT_APPLY_FAILURES` failures to apply the same commit, the core SHALL stall
that group with the reason. That surfaces the group as out of sync and starts its
recovery (group-membership: Orphaned device self-recovery). The commit is never
silently passed over. The client enforces this.

#### Scenario: A transient store error is retried
- **WHEN** Alice's phone cannot write the merge of Bob's commit at `server_seq` 40
  once, and Bob's next message at `server_seq` 41 is already on the stream
- **THEN** the phone does not process or ack 41, reconnects, applies 40 when the
  server delivers it again, and then reads 41

#### Scenario: A commit that never applies is surfaced
- **WHEN** Alice's phone fails `MAX_COMMIT_APPLY_FAILURES` times to apply the same
  commit in her DM with Bob
- **THEN** the DM is stalled with the reason, its chat shows as out of sync, and the
  phone asks to be re-added to that DM

### Requirement: Refused uploads fail promptly
The core SHALL NOT leave a picture, voice message or video waiting for days because
the server refuses its blob. When `Blobs.UploadBlob` answers `RESOURCE_EXHAUSTED`
(the blob store is full, or too many uploads from this device or at once), the core
SHALL try again at most `MAX_BLOB_EXHAUSTED_RETRIES` times in a row and then mark
the message failed with the server's reason. When it answers `FAILED_PRECONDITION`,
`OUT_OF_RANGE`, `UNIMPLEMENTED` or `DATA_LOSS`, the core SHALL mark the message
failed at once with the reason. The client enforces this.

#### Scenario: A full blob store fails the voice message
- **WHEN** Bob sends a voice message and every `UploadBlob` is answered
  `RESOURCE_EXHAUSTED` "the blob store is full"
- **THEN** after `MAX_BLOB_EXHAUSTED_RETRIES` tries the message shows as failed with
  a reason naming the voice message and the server's words, and Bob can resend it

#### Scenario: A rate limit that clears in time is ridden out
- **WHEN** Bob's first upload is answered `RESOURCE_EXHAUSTED` once and the next try
  succeeds
- **THEN** the message goes out as normal

### Requirement: Core logs reach the platform log
The app's core SHALL forward its `tracing` records at level info and above to the
platform log, in debug and release builds: logcat on Android (tag `vyajena-core`)
and os_log on iOS (subsystem `com.purplechaamba.vyajena`, category `core`). These
records SHALL carry ids, epochs, sizes, counts and reasons only, never message
content, keys or tokens. Setting up the forwarding SHALL happen once per process
and SHALL NOT fail the core's open. The bridge enforces this.

#### Scenario: A refused commit is readable on a release phone
- **WHEN** the core on a release build of the app refuses a commit in a DM
- **THEN** `adb logcat -s vyajena-core` shows a line with the `server_seq` and the
  reason, and no message text

### Requirement: Normalized video is upright
Native video normalization SHALL produce an MP4 whose pixels are already in the
clip's capture (display) orientation, with no residual rotation metadata (an
identity display matrix; on Android the muxer orientation hint SHALL be 0). The
plugin SHALL bake the source's capture rotation into the output frames rather than
preserving stored pixels plus a rotation tag, because a rotation tag is honored
inconsistently by players across iOS, Android and the simulator — a portrait clip
left with a 90° tag plays sideways. The first frame handed to the core for the
ThumbHash SHALL be in that same upright orientation (iOS extracts it with the
preferred transform applied; Android SHALL rotate the retrieved frame by the
source rotation before returning its RGBA). The reported `width`/`height` SHALL be
the upright dimensions, matching the baked pixels. The client enforces this.

#### Scenario: Portrait recording baked upright
- **WHEN** Alice normalizes a portrait recording whose source stores landscape
  pixels with a 90° capture rotation
- **THEN** the plugin returns an MP4 whose frames are already upright (display
  orientation) with no residual rotation (identity matrix / orientation hint 0),
  and reports the upright `width`/`height`

#### Scenario: First frame is upright
- **WHEN** the plugin extracts the first frame of a rotated clip for the `Video`
  body's first-frame ThumbHash
- **THEN** the frame is in the capture (upright) orientation, so the poster blur
  the core computes from it is not sideways

### Requirement: Video orientation is verified on device
The baked-in rotation of the MediaCodec and AVFoundation normalize paths SHALL be
verified on a real device (and the simulator) with a portrait recording on both
platforms, because the GL-blit rotation and the export video-composition are not
reachable by the workspace's CI unit tests (they need a real hardware
encoder/device), as recorded for the original `video-messages` native spike. The
Dart dimension/aspect contract remains CI-unit-tested. The client enforces this.

#### Scenario: On-device check after build
- **WHEN** the normalize change is built and a portrait clip is sent between a real
  device and a receiver
- **THEN** the receiver shows the clip upright in both the poster and the
  full-screen player, confirming the bake (CI alone cannot exercise the codec path)

### Requirement: Resume a staged own commit across a restart
The core SHALL persist, next to each own membership commit it stages and sends, a
typed record of the job that produced the commit (the job's kind and the fields the
core needs to redo it: the target group, the user, the device, and any chained
follow-up job). The record SHALL round-trip every job that can stage such a commit,
including the follow-up job chained after a group removal.

When the core starts and finds a staged own commit still pending (held locally,
not yet merged), it SHALL resume **that** job — the same group and the same chained
follow-up work — and no other, so the pending commit the server will see is finished
exactly as the crashed run intended.

When the stored record cannot be parsed into a known job, the core SHALL discard the
pending commit — clearing both the staged commit and the stored record locally and
logging it — rather than resume a different job in its place. The core SHALL NOT
reinterpret an unrecognised record as a leaf rotation or any other membership change.

#### Scenario: Rotation resumes as a rotation
- **WHEN** Bob's core stages its own leaf rotation, writes it to the pending-commit
  row, and the process restarts before the server accepts it
- **THEN** on restart the core resends that same rotation and no other commit

#### Scenario: Group removal keeps its follow-up
- **WHEN** the admin removes Carol, whose devices are in a named group, so the core
  stages the named-group removal with the follow-up `Admin.RemoveUser` chained after
  it, and the process restarts after that removal commit is staged but before the
  chain finishes
- **THEN** on restart the core finishes the named-group removal and then runs the
  chained `Admin.RemoveUser`, so Carol is removed from the group and fully removed as
  a user, not left removed from the group only

#### Scenario: Unrecognised stored commit is cleared, not reinterpreted
- **WHEN** the core starts with a pending own commit whose stored record it cannot
  parse into a known job
- **THEN** the core clears the pending commit and the stored record and logs it, and
  does not resume a leaf rotation or any other commit in its place

### Requirement: Prompt reconnection after a dropped stream
The app SHALL re-open the `Connect` stream and catch up (message-delivery: Ordered
delivery and catch-up) promptly after its stream drops, on returning to the
foreground, and on regaining network, using a bounded backoff rather than waiting
for a user action. A delivered wake push SHALL likewise cause the app to connect
and catch up. This ensures a wake push, or simply coming back online, reliably
drains any queued backlog. The client enforces this.

#### Scenario: Reconnect on resume
- **WHEN** the app returns to the foreground after being backgrounded and its
  stream had dropped
- **THEN** it re-opens `Connect` and catches up on any queued messages without the
  user doing anything

#### Scenario: Reconnect on network regain
- **WHEN** the device loses and then regains connectivity
- **THEN** the app re-opens `Connect` with a bounded backoff and catches up

#### Scenario: Wake push leads to catch-up
- **WHEN** the OS delivers the content-free wake push and the user opens it
- **THEN** the app connects and catches up on the backlog that triggered the push

#### Scenario: Backoff, not a tight loop
- **WHEN** the network is flapping and connect attempts keep failing
- **THEN** the app retries with a bounded backoff instead of reconnecting in a tight
  loop

### Requirement: Media the server will not store fails promptly
The core SHALL stop retrying a blob upload and fail the message with a clear reason
after the server has answered `UploadBlob` with `UNAVAILABLE` for a short bounded
number of consecutive attempts, rather than retrying silently until the blob's
time-to-live expires (seven days). The failure reason SHALL name the likely cause
(the server is not storing pictures / voice messages). A transient `UNAVAILABLE`
that clears within the bound still uploads; other retryable statuses
(unauthenticated, timeout) are unaffected and keep their existing retry policy.
The core enforces this and reports the failed send status to the UI (app-ui: Media
the server will not store shows an error).

#### Scenario: Persistent UNAVAILABLE fails the upload
- **WHEN** a connected session uploads a voice message's blob and the server
  answers `UNAVAILABLE` on every attempt because it has no blob store
- **THEN** after the bounded number of consecutive `UNAVAILABLE` attempts the core
  fails the message with a reason, instead of waiting seven days

#### Scenario: A brief outage still uploads
- **WHEN** the server answers `UNAVAILABLE` once or twice (its drive is remounting)
  and then accepts the blob within the bound
- **THEN** the upload succeeds and the message sends, with no failure shown

### Requirement: Sticker styling and encode
Sticker styling and encoding SHALL live in the shared Rust core, not in the native
platforms: the native `SegmentationSource` SHALL only produce the RGBA cutout, and
the core SHALL do the consistent work — optionally trim fully-transparent margins,
downscale the long edge to at most `protocol::blob_store::MAX_IMAGE_EDGE`, and encode
WebP-with-alpha within `protocol::blob_store::MAX_IMAGE_BYTES` — so every sticker is
encoded identically regardless of which engine made the mask. The native side SHALL
NOT encode the sticker, and the per-blob key SHALL never leave the core. For the MVP
the core SHALL apply no styling beyond trimming and encoding (richer styling is
future work). The client enforces this.

#### Scenario: Same encode for every engine
- **WHEN** a cutout arrives from `IosVision`, `AndroidMlKit` or any future
  `SegmentationSource`
- **THEN** the core trims, downscales and encodes WebP-with-alpha the same way, and
  the native side encodes nothing

#### Scenario: Key stays in the core
- **WHEN** a sticker is encoded and sent
- **THEN** the core holds the blob key and Dart and the native plugins never see it

### Requirement: Resume across restart
The core SHALL save its latest session token, with its expiry and renewal
point, in the key store each time it obtains or renews one, and SHALL load it
when the client starts, so a start within the token's life reuses it (the
session-resume path of `wire-transport`) instead of running the full
challenge/auth handshake. It SHALL reuse a loaded token only while it is before
its renewal point, and SHALL fall back to the full handshake when the token is
missing, unreadable, past its renewal point or rejected by the server with
`UNAUTHENTICATED`. The core SHALL keep the token only in the key store, never in
SQLite, a log or any other file, and SHALL delete it when the server answers
`Authenticate` or the stream with `PERMISSION_DENIED` and when it creates fresh
device keys. A key store failure SHALL NOT stop the client: it connects with the
full handshake.

#### Scenario: Reopen within the token's life
- **WHEN** Bob's app goes to the background, so the host calls `stop()`, and he
  reopens it two hours later, so the host calls `start()`, with his six-hour
  session token still before its renewal point
- **THEN** the core opens the new `Connect` stream with the saved token, the server
  issues no new session, and no `GetChallenge` or `Authenticate` is sent

#### Scenario: Reopen after the token is due for renewal
- **WHEN** Bob reopens the app after his saved token's renewal point
- **THEN** the core runs the full challenge/auth handshake and saves the fresh
  token

#### Scenario: Renewed token is the one saved
- **WHEN** Bob's core renews its session token while connected and the app is
  then stopped and started
- **THEN** the start resumes with the renewed token, not the first one

#### Scenario: Token kept only in the key store
- **WHEN** Bob's core has connected
- **THEN** the session token is in the key store and appears in no SQLite row,
  log line or file

#### Scenario: Token the server no longer holds
- **WHEN** Bob reopens the app with a saved token the server has since dropped, so the
  stream open is refused with `UNAUTHENTICATED`
- **THEN** the core runs the full handshake on the same attempt and connects

#### Scenario: Removed device forgets the token
- **WHEN** the admin removes Bob's phone and its core gets `PERMISSION_DENIED`
- **THEN** the saved token is deleted from the key store, and a later start does
  not try to resume

#### Scenario: Key store fails
- **WHEN** the key store cannot be read or written while Bob's core saves or loads
  the token
- **THEN** the core logs the failure without the token and connects with the full
  handshake

### Requirement: Video normalization in a native plugin
Video normalization SHALL run in a platform plugin (AVFoundation on iOS, MediaCodec
on Android), not in the pure-Rust core: the plugin SHALL transcode a gallery clip to
canonical H.264/MP4, downscale the long edge to the 480p target, cap the bitrate to
~1 Mbps and the size to the advertised maximum, and trim to ≤ 30 seconds; an in-app
recording SHALL already be H.264/MP4 at that target. The Rust core SHALL do only the
blob crypto. The normalized plaintext SHALL live only in the app's private,
encrypt-at-rest temporary store (the image/audio cache location) before the core
encrypts it, and SHALL be removed after. The decryption key SHALL stay in the core
and SHALL never reach Dart. This is a documented departure from the core owning every
media transform. The client enforces this.

#### Scenario: Gallery clip normalized by the plugin
- **WHEN** Alice picks and trims a gallery clip
- **THEN** the native plugin produces the canonical H.264/MP4 within the size cap and
  the core encrypts those bytes, with the key never leaving the core

#### Scenario: Plaintext not kept in the clear
- **WHEN** a video has been encrypted and sent
- **THEN** the normalized plaintext is gone from the encrypt-at-rest temp and only the
  ciphertext blob and the keyed `Content` remain

### Requirement: Saved sticker store
The core SHALL own a device-local saved-sticker store and SHALL send a saved sticker
without re-encoding it. The store SHALL hold each saved sticker as its core-encoded
transparent WebP (within `MAX_IMAGE_BYTES`) with `width`, `height`, ThumbHash, a
content hash and an added-at time, in device-local SQLite outside the MLS group state
and never uploaded, offering save (copying the bytes in), list, delete and reorder,
with content-hash dedup and the `protocol/` library cap. `send_saved_sticker` SHALL
take the stored bytes straight into the existing image blob crypto, upload-then-
`APPLICATION` send order, cache, ack-delete, expiry and resend as an `Image` body,
running no cutout and no WebP encode. Keys never leave the core and the image encode
pipeline is unchanged. The core enforces this.

#### Scenario: Store round-trip
- **WHEN** the app saves an encoded cutout, lists the library, then deletes it
- **THEN** the core persists the WebP with its metadata in device-local SQLite, returns
  it in the list, and removes it on delete, never uploading it to the server

#### Scenario: Send skips the encode step
- **WHEN** the app calls `send_saved_sticker` for a stored sticker in a DM
- **THEN** the core sends the stored WebP as an `Image` body through the unchanged blob
  path without re-running the cutout or the WebP encode

#### Scenario: Keys and encode unchanged
- **WHEN** a saved sticker is stored and sent
- **THEN** the blob crypto and the image encode pipeline are the existing ones, and no
  key leaves the core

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

### Requirement: Published build is operator-agnostic
The published client build SHALL embed no operator-specific server identity: no
default relay address, no `server_id`, no TLS SPKI pin, and no bootstrap invite.
All server identity SHALL be supplied at runtime from the invite the user applies
(device-identity: Invites), which carries the relay address, the TLS pin, and the
`server_id`. The client enforces this; a guard test asserts no such constant is
compiled in.

#### Scenario: Fresh install reaches no server on its own
- **WHEN** the app is installed and no invite has been applied
- **THEN** the core connects to nothing, because it holds no relay address, pin, or
  `server_id` from the build

#### Scenario: Two operators, one build
- **WHEN** the same published build is given operator A's invite on one phone and
  operator B's invite on another
- **THEN** each phone connects only to its own operator's server, pinned to that
  server's key from its invite, with no shared baked default

#### Scenario: Guard against a baked server
- **WHEN** the guard test scans the built client and app for a 32-byte TLS pin
  literal, a default `relay_address`, a `server_id` constant, or an embedded
  invite payload
- **THEN** it finds none and fails the build if any is introduced

