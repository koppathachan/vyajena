## ADDED Requirements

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

## MODIFIED Requirements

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
