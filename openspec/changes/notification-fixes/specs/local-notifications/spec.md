## ADDED Requirements

### Requirement: One unread rule
The core SHALL compute every unread number the app shows from one rule: a
conversation's unread count is its received messages after the read mark that
show in the history as new content, plus one for each game in it that waits on
the user. A game event (start, join, move, resign, timeout), a delete tombstone
and a deleted message SHALL NOT count as a message. A game SHALL count exactly
1 while it is unfinished, it is the user's move or its invite waits for the
user to join, and an event of it arrived after the read mark; it SHALL count 0
once the user moves, the game ends or the user resigns, and 0 once the user
opens the conversation (the read mark), as messages do. A game SHALL never
count once per move. A conversation that is muted or closed SHALL keep its own
row count but SHALL NOT count toward any total: the DM total in the lobby, the
notification summary's total and the app-icon badge. Whole-app mute additionally
empties the notification summary and the badge. The app SHALL bring the badge up
to date on every change of unread state (a message, a read, a mute, a chat list
change), not only when it leaves the foreground. The client enforces this.

#### Scenario: A game counts once while it is your move
- **WHEN** Bob starts a La Pipopipette game with Alice in the Work group
- **THEN** Work's unread count for Alice rises by 1 (the invite waits for her)
- **WHEN** Alice joins and Bob moves several times, the turn passing to her
- **THEN** the game still counts 1 for Alice, never one per move
- **WHEN** Alice moves and the turn passes to Bob
- **THEN** the game counts 0 for Alice and 1 for Bob

#### Scenario: Reading the chat clears the game
- **WHEN** it is Alice's move and she opens Work
- **THEN** the game counts 0 for her until another event of it arrives that
  leaves the move with her

#### Scenario: A finished game counts nothing
- **WHEN** the game ends or Alice resigns
- **THEN** the game counts 0 for her

#### Scenario: Muted and closed chats stay out of totals
- **WHEN** Alice has 2 unread in a muted DM with Bob, 3 in a closed DM with Carol
  and 1 in a DM with Dan
- **THEN** each row shows its own count, while the DM total, the notification
  total and the badge are 1

#### Scenario: Badge follows a read at once
- **WHEN** Alice reads the DM with Dan while the app is in front
- **THEN** the badge drops to 0 without the app going to the background

## MODIFIED Requirements

### Requirement: The device builds the notification locally
The core SHALL compute the user-facing notification on the device, after the device
wakes and catches up and decrypts locally (message-delivery: Ordered delivery and
catch-up), and SHALL NOT rely on the push payload for any of it. The one
exception is an iPhone whose app is not running: its Notification Service
Extension words the alert from the APNs payload's queued count ("3 new
messages") and decrypts nothing (change `notification-fixes`). For each
conversation with unread messages it SHALL produce a typed summary carrying the
conversation **type** (DM, named group, lobby, or admin-event) and an **unread
count**, and SHALL NOT carry a sender, message body or caption in v1 (metadata only).
The app SHALL render a local notification from this summary and SHALL NOT read
decrypted content for it. The notification content SHALL be the same on iOS and
Android. The client enforces this.

#### Scenario: One group, three unread
- **WHEN** Bob's phone wakes to a content-free push, catches up, and decrypts three
  new messages in the named group "Work"
- **THEN** the core emits a summary `{type: named_group, group: "Work", unread: 3}`
  and the app shows a local notification "3 new in Work", with no sender and no
  message text

#### Scenario: A DM
- **WHEN** Bob has two unread messages in a DM with Alice
- **THEN** the app shows "2 new messages" with no name and no text

#### Scenario: Nothing decrypted leaves the core for the notification
- **WHEN** the app builds any notification
- **THEN** the summary it reads from the core contains a type and a count only, and
  never a sender, message body, caption or other decrypted content
