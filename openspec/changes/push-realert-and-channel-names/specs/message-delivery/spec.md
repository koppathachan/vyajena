## ADDED Requirements

### Requirement: A rate-limited message gets one trailing ping
The server SHALL, when the 10-second message interval holds back a wake ping
(Content-free wake pings), send one trailing ping to that device as soon as the
interval ends, if the device then still has no open stream and a notifiable backlog
that is not already announced (An alerted backlog is not re-alerted). However many
messages arrive inside one interval, the server SHALL send at most one trailing ping
for them, and that ping starts the next interval. The trailing ping SHALL pass the
same checks as any other (mute, own messages, silent and control entries). Pending
trailing pings are held in memory: after a server restart the sweep catch-up covers
them. The server enforces this.

#### Scenario: A burst
- **WHEN** the admin sends five messages within 10 seconds while Alice's iPhone is
  offline
- **THEN** the server sends one wake ping at the first message and one trailing ping,
  with `queued` 5, when the 10 seconds end, and no more

#### Scenario: Delivered before the interval ends
- **WHEN** a second message is held back and Alice's phone connects and acknowledges
  both before the 10 seconds end
- **THEN** the server sends no trailing ping

### Requirement: A skipped alert is traceable
The server SHALL log at info level why an offline device got no wake ping or a
deferred one: no notifiable backlog, muted, no push token, already alerted, connected
meanwhile, rate-limited, deferred, or catch-up attempts exhausted. The line SHALL
carry only the redacted device id and the reason, never a token, username, group id
or content. A skip that repeats the device's last logged one, for the same newest
entry, SHALL NOT be logged again, so the 60-second sweep does not fill the log. The
server enforces this.

#### Scenario: A standing alert is logged once
- **WHEN** the sweep skips Alice's iPhone every minute because its backlog was already
  alerted
- **THEN** the server logs `reason="alerted"` once, and again only after a new message
  or a sent ping

## MODIFIED Requirements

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
own-access nudge sent in between. A message ping inside that interval is deferred to
its end, not dropped (A rate-limited message gets one trailing ping). A **nudge** — a periodic catch-up sweep ping or an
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
- **THEN** the server sends one wake ping at once, and a second one when 10 seconds
  have passed since the first

#### Scenario: Nudge cadence unchanged
- **WHEN** two catch-up sweeps would ping the same offline device less than
  60 seconds apart
- **THEN** the server sends at most one nudge ping to that device in the 60 seconds

### Requirement: Re-ping on stream loss with a backlog
The server SHALL request a content-free wake push for a device when its `Connect`
stream closes or is reaped for idle timeout while that device still has
undelivered queued entries and a push token, subject to the 10-second message
interval (Content-free wake pings); inside it the push is deferred to the
interval's end (A rate-limited message gets one trailing ping). This closes the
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
- **WHEN** the stream closes within 10 seconds of a wake push already sent to that
  device, with a message still queued
- **THEN** the server sends no second push inside those 10 seconds, and one when they
  end if the message is still queued and the device is still offline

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
and spends no attempt (An alerted backlog is not re-alerted). An attempt SHALL be
spent only when a push is sent: one the rate limit holds back spends none. A catch-up push is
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

#### Scenario: A rate-limited try spends no attempt
- **WHEN** sweeps run for Alice's offline Android phone inside the 60 seconds after a
  wake push to it
- **THEN** they send nothing and its attempt count does not change, so all
  `CATCH_UP_MAX` catch-up pushes are still sent later

### Requirement: No undelivered message is left unpinged
A stored, undelivered queued entry for an offline device with a push token SHALL
keep producing content-free wake pushes — within the one-per-60-second limit and
the catch-up attempt bound — until the entry is delivered, it expires
(Expiry and gap notice), or, for an APNs token, a platform-accepted wake push has
announced it and no stream has opened since (An alerted backlog is not
re-alerted), so no message sits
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
  alerted again for it while it stays closed; the message is delivered when she opens
  the app

### Requirement: An alerted backlog is not re-alerted
The server SHALL NOT request another wake push for a device whose push token is an
APNs token while every notifiable entry in its backlog is at or below the newest
one that an earlier wake push for that device, accepted by the platform
(`SendResult::Sent`), already announced and the device has opened no `Connect`
stream since that push. The server SHALL record that newest
announced entry (its `server_seq`) per device when the platform accepts the push,
read in the same step that counts the push's `queued`, and SHALL forget it when the
device opens a stream, because the iPhone app clears its shown alerts when it opens.
What is still queued when that stream closes is therefore announced once more (Re-ping
on stream loss with a backlog), and not again until the next stream or a newer entry.
A push still in flight when the stream opens records nothing. This holds for the sweep
catch-up, the trailing ping and the re-ping on stream loss; a newly stored notifiable entry is above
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

#### Scenario: Opened briefly without delivery
- **WHEN** Alice's iPhone was alerted for a queued message, opens a `Connect` stream
  and closes it without acknowledging the message
- **THEN** the server requests one more wake push for the phone, and no further one
  across many sweeps while it stays closed

#### Scenario: Opened and delivered
- **WHEN** Alice's iPhone was alerted for a queued message, opens a stream and
  acknowledges the message, and the stream closes
- **THEN** the server requests no further wake push for it
