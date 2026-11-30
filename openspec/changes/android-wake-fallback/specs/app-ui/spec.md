## ADDED Requirements

### Requirement: Android shows a wake at once
The app SHALL, on Android, post the fixed notification "New message" before it
catches up when a content-free wake arrives while the app is not in front and
notifications are allowed, so a wake is never silent. After the catch-up it SHALL
replace it with the metadata-only notifications without alerting again, remove it
when there is nothing to show, and leave it when the catch-up failed. It carries no
sender, message text or conversation. The client enforces this.

#### Scenario: Cold start too slow for the push callback
- **WHEN** Bob's Android phone, app swiped away, gets a wake and the catch-up takes
  15 seconds
- **THEN** "New message" shows at once, and is replaced by "1 new in Work" when the
  catch-up finishes, with one alert in all

#### Scenario: Nothing to show
- **WHEN** a wake arrives and the catch-up finds nothing unread to show
- **THEN** the "New message" notification is removed

#### Scenario: Catch-up fails
- **WHEN** a wake arrives and the device cannot reach the server
- **THEN** "New message" stays until the app is opened

#### Scenario: App in front
- **WHEN** a wake arrives while Bob has the app open
- **THEN** no notification is posted

### Requirement: Android catches up outside the push callback
The app SHALL, on Android 12 and later, run a wake's catch-up in an expedited job
with network, capped at 30 seconds, not inside the push callback; a wake that arrives
while that job runs SHALL make it catch up once more. Where the job cannot run, the
catch-up SHALL run in the push callback as before. The client enforces this.

#### Scenario: A second message during the catch-up
- **WHEN** a wake arrives while the job for an earlier wake is still catching up
- **THEN** the job catches up once more before it finishes, and both messages are
  in the notification

### Requirement: Android notifications carry the brand
Every notification the app posts on Android SHALL use the brand colour `#E6D84D`
as its accent and the app's launcher icon as its large icon; the status-bar small
icon SHALL stay the single-colour "വ്യ" glyph the platform requires. The client
enforces this.

#### Scenario: A notification in the shade
- **WHEN** Bob pulls down the shade with "3 new in Work" showing
- **THEN** the notification shows the yellow accent and the app icon, not a plain
  grey glyph
