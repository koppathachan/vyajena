## ADDED Requirements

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

## MODIFIED Requirements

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
