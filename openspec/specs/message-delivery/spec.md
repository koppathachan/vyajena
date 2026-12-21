# message-delivery Specification

## Purpose
TBD - created by archiving change core-wire-protocol. Update Purpose after archive.
## Requirements
### Requirement: Envelope
Every message on the `Connect` stream SHALL be carried in an `Envelope` with a
client-generated 16-byte `msg_id`, the `group_id`, the `epoch`, a `kind`
(`APPLICATION`, `COMMIT`, `WELCOME` or `PROPOSAL`) and the MLS message bytes as
`ciphertext`. Only the server SHALL send `WELCOME` envelopes. A `COMMIT` envelope
SHALL carry the Welcome the commit creates, if any, together with its recipient
devices. The server SHALL set `sender` from the authenticated device and SHALL add a
per-group `server_seq` and an `accepted_at` time when it accepts the envelope.

#### Scenario: Sender cannot be spoofed
- **WHEN** a device sends an envelope
- **THEN** recipients see the sender as the device that authenticated the stream,
  regardless of anything the client put in the envelope

### Requirement: Framing matches the envelope
The server SHALL parse the MLS framing of every envelope and SHALL reject it with
`MALFORMED` if its group id, epoch or content type do not match the envelope's
`group_id`, `epoch` and `kind`. `APPLICATION` envelopes SHALL carry an MLS
`PrivateMessage`; `COMMIT` and `PROPOSAL` envelopes SHALL carry an MLS
`PublicMessage`. The server SHALL reject a client-sent envelope of kind `WELCOME`
with `MALFORMED`.

#### Scenario: Mismatched epoch
- **WHEN** an envelope says epoch 7 but its MLS header says epoch 6
- **THEN** the server rejects it with `MALFORMED`

#### Scenario: Encrypted commit
- **WHEN** a `COMMIT` envelope carries a `PrivateMessage`
- **THEN** the server rejects it with `MALFORMED`

#### Scenario: Client sends a Welcome on its own
- **WHEN** a client sends an envelope of kind `WELCOME`
- **THEN** the server rejects it with `MALFORMED` and delivers nothing

### Requirement: Welcome travels with its commit
A client SHALL send a Welcome only inside the `COMMIT` envelope that creates it,
as a Welcome bundle holding the MLS `Welcome` bytes and the recipient devices.
The server SHALL reject the whole envelope with `MALFORMED` if the bundle is on any
other kind, if its Welcome does not parse as an MLS `Welcome`, if its recipients
are not exactly the devices the commit adds, or if a commit that adds devices
has no bundle. The server SHALL accept or reject the commit and its Welcome together.
Only after accepting the commit SHALL the server send each recipient a `WELCOME`
envelope carrying the Welcome bytes, the commit's `msg_id`, `sender`,
`server_seq` and `accepted_at`, and the epoch the commit creates.

#### Scenario: Commit and Welcome accepted together
- **WHEN** the server accepts a `COMMIT` that adds Carol's phone and carries its
  Welcome
- **THEN** Carol's phone receives a `WELCOME` envelope at the commit's
  `server_seq`, and the other members receive the commit

#### Scenario: Rejected commit drops its Welcome
- **WHEN** the server rejects a `COMMIT` that carries a Welcome, for any reason
- **THEN** no device ever receives that Welcome and nothing is stored

#### Scenario: Welcome for a device the commit does not add
- **WHEN** a `COMMIT` adds Carol's phone but its Welcome bundle also lists Bob's
  tablet
- **THEN** the server rejects the envelope with `MALFORMED`

### Requirement: Accepted means durable
The server SHALL send `Accepted` for an envelope only after it has durably written the
envelope and every queue or log entry it creates. The client SHALL show a message
as sending until it receives `Accepted` for its `msg_id`, then as accepted.

#### Scenario: server crashes before writing
- **WHEN** the server crashes after receiving an envelope but before committing it to
  disk
- **THEN** the client never receives `Accepted` and retries on reconnect

### Requirement: Idempotent sends
The server SHALL deduplicate accepted envelopes on (sender device, `msg_id`) for at
least 7 days; rejected envelopes SHALL leave no dedup record. A retry with the
same `msg_id`, identical ciphertext and an identical Welcome bundle SHALL receive
the original result without creating new entries. A retry with the same `msg_id`
and different ciphertext or a different Welcome bundle SHALL be rejected with
`DUPLICATE_MISMATCH`.

#### Scenario: Retry after lost ack
- **WHEN** a client resends an envelope it already sent because the `Accepted`
  result was lost
- **THEN** the server returns the original `server_seq` and recipients get the message
  once

### Requirement: Strict epoch rule
The server SHALL reject any envelope whose epoch is not the group's current epoch with
`STALE_EPOCH`, returning the current epoch. On `STALE_EPOCH` the client SHALL
process the pending commits, re-encrypt in the current epoch and resend with
the same `msg_id`.

#### Scenario: Message sent across a commit
- **WHEN** a device sends an application message in epoch 4 after the server accepted
  a commit moving the group to epoch 5
- **THEN** the server rejects it with `STALE_EPOCH` and current epoch 5

#### Scenario: Racing commits
- **WHEN** two devices each send a commit for epoch 4
- **THEN** the server accepts the first, moves the group to epoch 5, and rejects the
  second with `STALE_EPOCH`

### Requirement: Per-device queues
For each accepted `APPLICATION` envelope the server SHALL create one queue entry per
active member device of the group other than the sender device. A queue SHALL hold at
most 1,000 application entries. When an envelope would exceed a device's cap, the
server SHALL accept the envelope for everyone else, SHALL NOT queue it for that
device, and SHALL mark that device undeliverable (group-membership: Inactive devices
are kept out) — stopping its queueing and dropping its queued entries, but issuing no
Remove and leaving its membership unchanged. The server SHALL never reject a send
because of another device's queue, and SHALL never shrink a group because a device's
queue filled.

#### Scenario: Sender's other devices receive the message
- **WHEN** Alice sends from her phone
- **THEN** her tablet receives the message like every other member device

#### Scenario: Full queue
- **WHEN** one recipient device already has 1,000 queued application entries
- **THEN** the send is accepted, every other device receives it, and the full device
  is marked undeliverable but stays a member of the group

### Requirement: Commit log
The server SHALL append every accepted `COMMIT` and `PROPOSAL` to the group's commit
log and SHALL keep a delivery cursor per member device. An accepted commit's
Welcome SHALL be stored with it and delivered only to its recipients, in place of
the commit. A device that an accepted commit both keeps as a member and re-adds (its
old leaf Removed and a fresh leaf Added in the same commit) SHALL receive exactly ONE
entry for that commit — its Welcome — never both the commit and the Welcome, so the
accept never queues a duplicate delivery for it. `COMMIT`, `PROPOSAL` and `WELCOME`
entries SHALL be exempt from the application queue cap and from the application expiry
(Expiry and gap notice). The server SHALL keep each such entry until every device that
must receive it has acknowledged it, or until `commit_log_ttl` after its `accepted_at`,
whichever comes first; it SHALL then delete the lagging device's delivery of that
entry and SHALL delete the entry once no device still needs it. Dropping a device's
commit-log entries this way SHALL NOT change the device's membership
(group-membership: Liveness never shrinks a group); a device behind dropped entries is
restored through re-add (group-membership: Manual re-add by explicit action).

#### Scenario: Commit kept for an offline member
- **WHEN** a member device has been offline for 5 days and `commit_log_ttl` is 30 days
- **THEN** every commit since its cursor is still available to it

#### Scenario: Undeliverable member still has its commits
- **WHEN** a member device is marked undeliverable and then reconnects within
  `commit_log_ttl`
- **THEN** it receives every commit since its cursor and catches up without a re-add

#### Scenario: Commit dropped past the retention bound
- **WHEN** a device has not acknowledged a commit-log entry by `commit_log_ttl` after
  the entry's `accepted_at`
- **THEN** the server deletes that device's delivery of the entry, leaves the device a
  member, and the device is restored through re-add if it later returns behind it

#### Scenario: A re-added member gets only its Welcome
- **WHEN** an accepted commit Removes a still-active member's old leaf and Adds the
  same device back in the same commit (a welcome-recovery re-add)
- **THEN** the server queues that device exactly one entry for the commit — its
  Welcome — with no duplicate delivery, so the write succeeds and the committer's
  stream is not torn down

### Requirement: Ordered delivery and catch-up
The server SHALL deliver to each device its commit log entries, welcomes and queued
application entries merged in `server_seq` order. A reconnecting device SHALL
receive everything after its cursor in that order before any live traffic. On the
committing device's own stream, the server SHALL deliver every entry for that device
with a `server_seq` below an accepted commit's `server_seq` before it sends the
`Accepted` result for that commit.

#### Scenario: Catch-up across an epoch change
- **WHEN** a device was offline while message M1 (epoch 4), commit C (epoch 4 to 5)
  and message M2 (epoch 5) were accepted
- **THEN** on reconnect it receives M1, then C, then M2

#### Scenario: Message just before own commit
- **WHEN** Bob's message M (epoch 5) is accepted at `server_seq` 10 and Alice's
  commit C (epoch 5 to 6) at `server_seq` 11
- **THEN** Alice's stream delivers M before `Accepted` for C, so she decrypts M in
  epoch 5 before she merges C

### Requirement: Acknowledgement
A client SHALL acknowledge with the highest `server_seq` it has durably processed,
per group. The server SHALL then delete that device's queue entries up to that
sequence, advance its commit-log cursor, and not redeliver them.

#### Scenario: Ack deletes queue entries
- **WHEN** a device acknowledges `server_seq` 120
- **THEN** the server deletes that device's queue entries up to 120 and the next
  reconnect starts after 120

### Requirement: Expiry and gap notice
The server SHALL delete `APPLICATION` queue entries 7 days after `accepted_at`, as a
backstop for devices that connect but never acknowledge. When a device next
connects after entries for it expired, the server SHALL send it a gap notice with the
time of the newest expired entry, so the client can show "messages before X
expired".

#### Scenario: Device that never acks
- **WHEN** a connected device has not acknowledged an entry for 7 days
- **THEN** the server deletes the entry and sends the device a gap notice

### Requirement: Content-free wake pings
The server SHALL send a wake ping through FCM or APNs when it adds a **notifiable**
entry to the queue of a device that has no open `Connect` stream and has a push
token. A notifiable entry is an `APPLICATION` envelope that is **not** marked
`silent`. The server SHALL NOT send a wake ping to a device whose undelivered queue
holds only control envelopes (`COMMIT`, `WELCOME`, `PROPOSAL`) and/or `silent`
`APPLICATION` envelopes; those entries stay queued and the device receives them on
its next `Connect`. A device with an **open** stream SHALL still be woken on that
stream for every kind, `silent` envelopes included. The ping SHALL contain no
message content, sender, group id or message count.

The per-device wake-ping rate limit is **reason-aware**. A wake ping for a
newly-queued notifiable message — the write path, and the stream-loss re-ping that
exists to deliver a pending message — SHALL be allowed once at least
`NEW_MESSAGE_PING_MIN_INTERVAL` (10 seconds) have passed since the last such
*message* ping to that device, and SHALL NOT be suppressed by a catch-up or
own-access nudge sent in between. A **nudge** — a periodic catch-up sweep ping or an
own-access admin-event ping — SHALL be sent at most once per device per 60 seconds
and SHALL NOT reset or consume the message interval. Because the wake payload carries
a fixed `collapse_key`, repeated pings within these intervals collapse to a single
notification on the device.

A sending client SHALL set `Envelope.silent` on an `APPLICATION` envelope whose
encrypted `Content` carries no user-visible message — a profile update, a
group-settings change or a message-deletion tombstone — and SHALL leave it unset on a
text, image, audio or video message and on every control envelope. The server SHALL
read `silent` from the client-set plaintext field; a server that predates the field
treats every envelope as not `silent`.

#### Scenario: Offline device
- **WHEN** an `APPLICATION` message that is not `silent` is queued for a device with
  no open stream
- **THEN** the server sends one wake ping with no content to that device's push token

#### Scenario: Connected device
- **WHEN** a message is queued for a device with an open stream
- **THEN** the server delivers it on the stream and sends no wake ping

#### Scenario: Offline device with only a control envelope
- **WHEN** a `COMMIT`, `WELCOME` or `PROPOSAL` is queued for a device with no open
  stream and no pending notifiable entry
- **THEN** the server sends no wake ping, and the device receives the control
  envelope on its next `Connect`

#### Scenario: Offline device with only a silent application envelope
- **WHEN** a `silent` `APPLICATION` envelope (a profile update, a group-settings
  change or a message-deletion tombstone) is queued for a device with no open stream
  and no pending notifiable entry
- **THEN** the server sends no wake ping, and the device receives the envelope on its
  next `Connect`

#### Scenario: Silent envelope followed by a message
- **WHEN** a `silent` `APPLICATION` envelope is queued for an offline device, and
  later a non-`silent` `APPLICATION` message is queued for it
- **THEN** the server sends no wake ping for the silent envelope and one wake ping
  once the message is queued

#### Scenario: Catch-up sweep ignores a silent-only backlog
- **WHEN** the periodic catch-up sweep runs and an offline device's undelivered queue
  holds only control and/or `silent` `APPLICATION` envelopes
- **THEN** the sweep sends no catch-up ping for that device and spends none of its
  catch-up budget

#### Scenario: A nudge does not starve a real message
- **WHEN** a catch-up or own-access nudge was sent to an offline device less than
  60 seconds ago, and a new notifiable message is then queued for it at least
  10 seconds after the last message ping
- **THEN** the server sends a wake ping for the message; the recent nudge does not
  suppress it

#### Scenario: Message floor
- **WHEN** two notifiable messages are queued for an offline device less than
  10 seconds apart
- **THEN** the server sends one wake ping, and the second message's ping is sent only
  once 10 seconds have passed since the first

#### Scenario: Nudge cadence unchanged
- **WHEN** two catch-up sweeps would ping the same offline device less than
  60 seconds apart
- **THEN** the server sends at most one nudge ping to that device in the 60 seconds

### Requirement: Deletion retracts undelivered copies
The server SHALL, on accepting an `APPLICATION` envelope whose `Envelope.deletes`
names a target and only after authorising the delete (message-deletion: Who may
delete), find the target from `(group_id, target_sender, target_msg_id)`, delete the
target's `APPLICATION` queue entries for every device of the group that has not yet
acknowledged them, and then deliver the Delete envelope to every member device as
usual. A device that had not yet been delivered the target SHALL therefore never
receive its plaintext, only the delete. The server SHALL accept the delete even when
no such target exists. This retract is the one case in which the server removes an
accepted, undelivered `APPLICATION` entry, and it SHALL always be paired with the
delivered delete, so no message is dropped silently (invariant: Accepted means
durable). The server enforces this.

#### Scenario: Offline receiver never gets the original
- **WHEN** Alice deletes a message while Carol's phone is offline and has not acked
  it
- **THEN** the server deletes that queued entry for Carol, and on reconnect Carol
  receives the delete but never the original plaintext

#### Scenario: Online receiver gets the delete over the original
- **WHEN** Bob already received the message and Alice deletes it
- **THEN** Bob receives the delete and his client shows a tombstone over his stored
  copy

#### Scenario: Delete of an unknown target
- **WHEN** the deleted message had already expired from the queues
- **THEN** the server still accepts the delete and delivers it

#### Scenario: Racing acknowledgement
- **WHEN** Carol acks the target at the same moment the delete lands
- **THEN** the retract finds the entry already gone and the delete is still
  delivered to Carol

### Requirement: Re-ping on stream loss with a backlog
The server SHALL request a content-free wake push for a device when its `Connect`
stream closes or is reaped for idle timeout while that device still has
undelivered queued entries and a push token, subject to the existing
one-per-device-per-60-second limit (Content-free wake pings). This closes the
window in which messages are queued against a stream that is open but dead: those
entries get a push as soon as the server treats the device as offline, instead of
no push at all. The push payload is unchanged — the one fixed "New message", no
content, sender or count. The server enforces this.

#### Scenario: Messages queued during the zombie window
- **WHEN** Alice's phone backgrounds, messages are queued for it while its stream
  is still open, and the server then reaps that stream for idle timeout with the
  backlog still undelivered
- **THEN** the server requests one content-free wake push for the phone, where
  before the reap left the backlog with no push

#### Scenario: Still rate-limited
- **WHEN** the stream is reaped within 60 seconds of a store-time wake push already
  sent to that device
- **THEN** the server sends no second push in that window; the single push stands

#### Scenario: No backlog, no push
- **WHEN** a device's stream closes and it has no undelivered queued entries
- **THEN** the server requests no wake push for it

### Requirement: Sweep catch-up wake ping
On each periodic sweep the server SHALL request a content-free wake push for every
device that has no open `Connect` stream, has undelivered queued entries, and has a
push token, rate-limited by the one-per-device-per-60-second rule, and SHALL repeat
this on later sweeps until the device reconnects and acknowledges its backlog (the
queue drains) or a bounded number of catch-up attempts for that backlog is reached.
A wake push dropped by the rate limit, collapsed with an earlier one, or lost in
transit is therefore retried rather than lost after one attempt. A device with an
APNs token whose backlog a platform-accepted wake push already announced is skipped
and spends no attempt (An alerted backlog is not re-alerted). A catch-up push is
still a single content-free "New message" and is still subject to any notification
suppression (mute-notifications: A muted conversation gets no wake push). The server
enforces this.

#### Scenario: A lost ping is retried
- **WHEN** the one store-time wake push for Alice's offline Android phone is lost,
  and her phone is still offline with the message undelivered
- **THEN** a later sweep requests another wake push for the phone, within the
  rate limit, so the ping is not lost after a single attempt

#### Scenario: Catch-up stops once the backlog drains
- **WHEN** Alice's phone reconnects, catches up, and acknowledges all its queued
  entries
- **THEN** the sweep requests no further catch-up push for it and its attempt count
  resets

#### Scenario: Bounded attempts for a dead device
- **WHEN** a device never reconnects and its backlog stays undelivered
- **THEN** the sweep stops requesting catch-up pushes after the bounded number of
  attempts, and a platform "unregistered" response clears the token entirely
  (push: Push errors)

#### Scenario: The attempt bound survives a server restart
- **WHEN** a device has already used its bounded catch-up attempts while offline
  and the server restarts with the backlog still undelivered
- **THEN** the sweep does not resume catch-up pushes for it — the attempt count is
  durable, so a restart hands no fresh budget — until the device drains its backlog
  or reconnects, which resets the count

#### Scenario: Connected device is never swept-pinged
- **WHEN** a device has an open `Connect` stream
- **THEN** the sweep requests no wake push for it, whatever its backlog, because it
  is receiving on the stream

### Requirement: No undelivered message is left unpinged
A stored, undelivered queued entry for an offline device with a push token SHALL
keep producing content-free wake pushes — within the one-per-60-second limit and
the catch-up attempt bound — until the entry is delivered, it expires
(Expiry and gap notice), or, for an APNs token, a platform-accepted wake push has
announced it (An alerted backlog is not re-alerted), so no message sits
pinged-once-and-forgotten or, in the zombie window, never pinged. This invariant is
satisfied together by Content-free wake pings, Re-ping on stream loss with a
backlog, and Sweep catch-up wake ping. The server enforces this.

#### Scenario: Nothing goes silent
- **WHEN** a message is stored for Alice's offline Android phone and the first push
  does not result in a reconnect
- **THEN** the phone keeps being nudged by catch-up pushes (rate-limited, bounded)
  until it reconnects and receives the message, or the message expires — never
  left silently undelivered pending a manual reopen

#### Scenario: An iPhone alert stands
- **WHEN** a message is stored for Alice's offline iPhone and the platform accepts
  the wake push, which shows "New message"
- **THEN** the alert stands as the message's announcement and the phone is not
  alerted again for it; the message is delivered when she opens the app

### Requirement: Wake push payload is content-free and metadata-minimal
The server SHALL build every wake push to FCM or APNs (message-delivery:
Content-free wake pings) so that its payload carries no message content, no sender,
no `group_id` and no message count. The payload MAY carry only the platform wake
mechanism and, as a fallback, the one fixed generic string "New message"; all
user-visible detail beyond that generic string SHALL be computed on the device
(local-notifications: The device builds the notification locally). On iOS the push
SHALL be an alert carrying the generic string with `mutable-content` set, so the
device can rewrite it locally while the generic string shows if it cannot. On
Android the push SHALL be a high-priority data message carrying no content, waking
the app to build the notification. The server enforces the payload shape; the same
rule governs both providers.

#### Scenario: iOS payload carries only a wake and the generic fallback
- **WHEN** the server sends a wake push to Bob's offline iPhone for a new message
- **THEN** the APNs payload's only text is "New message", it sets `mutable-content`,
  and it contains no sender, `group_id` or count

#### Scenario: Android payload carries no content
- **WHEN** the server sends a wake push to Bob's offline Android phone
- **THEN** the FCM payload is a data message with no message content, sender,
  `group_id` or count, and no notification body other than the generic fallback path

#### Scenario: No count in the payload even when many are queued
- **WHEN** five messages are queued for Bob's offline device
- **THEN** the wake push still carries no number; the device computes "5 new" itself
  after catching up

### Requirement: Content-free wake for an own-access admin-event
The server SHALL send one content-free wake push (Wake push payload is content-free
and metadata-minimal) to a device when the device's own user is removed from a
conversation or a conversation the user is in is closed, and when the user is added
to a new named group, even though the triggering envelope is control traffic
(message-delivery: Content-free wake pings as revised by `push-kind-aware`). The
server SHALL derive these from the membership it already holds authoritatively and
SHALL put none of it in the payload; the device renders the fixed phrase from the
core notice it receives on its next `Connect` (local-notifications: Admin-event
notifications are fixed, content-free phrases). The server enforces this.

#### Scenario: Removal wakes the removed device
- **WHEN** the admin removes Bob from "Work" and Bob's phone is offline with a push
  token
- **THEN** the server sends one content-free wake push, carrying nothing about the
  removal, and Bob's phone shows "You were removed from Work" after it catches up

#### Scenario: Ordinary control backlog still does not wake
- **WHEN** an offline device's only backlog is a commit that re-keys the group and
  does not change that user's membership
- **THEN** the server sends no wake push (unchanged from `push-kind-aware`)

### Requirement: A muted conversation's backlog never alerts a device
The server SHALL NOT count a pending `APPLICATION` entry in a conversation the
device's user has muted when deciding whether an offline device has a backlog to
alert for, and SHALL NOT count any entry for a user who muted the whole app. A
device whose only notifiable backlog is muted is therefore sent no wake push by
the sweep catch-up, the re-ping on stream loss, or an unrelated control envelope
in another conversation, since the device could show nothing for it (a phantom
alert on iOS, where a pushed alert cannot be withdrawn). The entry stays queued and
arrives on the device's next `Connect`. The server enforces this.

#### Scenario: A muted backlog is not swept
- **WHEN** Bob muted "Work", is offline with a push token, and his only queued
  entry is a message in "Work"
- **THEN** repeated sweeps send him no wake push, and the message is still there on
  his next `Connect`

#### Scenario: A muted backlog does not ride another conversation's control traffic
- **WHEN** the same muted "Work" message is queued and a commit arrives in an
  unmuted group
- **THEN** the server sends Bob no wake push

### Requirement: An alerted backlog is not re-alerted
The server SHALL NOT request another wake push for a device whose push token is an
APNs token while every notifiable entry in its backlog is at or below the newest
one that an earlier wake push for that device, accepted by the platform
(`SendResult::Sent`), already announced. The server SHALL record that newest
announced entry (its `server_seq`) per device when the platform accepts the push,
read in the same step that counts the push's `queued`. This holds for the sweep
catch-up and the re-ping on stream loss; a newly stored notifiable entry is above
the mark and is announced as before. A wake push that was rate-limited, refused,
deferred or not sent records nothing, so it is retried (Sweep catch-up wake ping).
An FCM token is not affected: its wake is a data message that makes the app catch
up, not an alert. An own-access admin-event wake has no backlog and is not
affected. The server enforces this.

#### Scenario: One message, one alert
- **WHEN** the admin sends one message to the lobby while Alice's iPhone (an APNs
  token) is offline, the platform accepts the wake push, and the phone stays
  offline across many sweeps
- **THEN** the server requests exactly one wake push for the phone, not one per
  sweep

#### Scenario: A new message alerts again
- **WHEN** Alice's iPhone was alerted for one queued message and stays offline, and
  Bob sends her a new DM message more than 10 seconds later
- **THEN** the server requests one more wake push, with `queued` 2

#### Scenario: A dropped alert is retried
- **WHEN** the wake push for Alice's offline iPhone comes back `NotSent` from the
  notifier
- **THEN** the next sweep requests another wake push for the phone

#### Scenario: An Android phone is unchanged
- **WHEN** Carol's Android phone (an FCM token) stays offline with a queued message
- **THEN** the sweep keeps requesting catch-up wakes for it as before, up to the
  bound

### Requirement: Own messages do not alert
The server SHALL NOT count, toward a device's wake push or its `queued` count, an
entry whose sender is a device of that device's own user (the local sender
device, or the recorded sender of a federated envelope). The entry is still queued
and delivered on the next connect; only the push is skipped. The server enforces
this.

#### Scenario: Writing from the desktop
- **WHEN** Alice sends a lobby message from her laptop while her iPhone is offline
- **THEN** the server requests no wake push for her iPhone, now or from a later
  sweep, and the message reaches the iPhone when it next connects

#### Scenario: Someone else's message still alerts
- **WHEN** the admin then sends a message to the lobby
- **THEN** Alice's iPhone gets one wake push with `queued` 1

