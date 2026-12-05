## ADDED Requirements

### Requirement: A joining device makes missing history clear
The app SHALL make clear, on a device that holds no earlier history for a
conversation it is a member of, that messages from before it joined are not on it,
rather than present a silently empty conversation. The app enforces this. It is the
floor that holds under every case, including when no other device of the user is
online to supply history. It is distinct from the re-add "messages were not kept"
notice (group-membership: Automatic re-add).

#### Scenario: Freshly linked tablet shows the notice, not a blank chat
- **WHEN** Alice links her tablet and opens the lobby before any backfill arrives
- **THEN** the lobby shows a notice that messages from before the tablet joined are
  not on it, so the empty history is explained rather than looking like an error

#### Scenario: Notice is only on the joining device
- **WHEN** Alice's original phone opens the same lobby
- **THEN** it shows its full history and no such notice

#### Scenario: Notice clears once history is backfilled
- **WHEN** a history bundle arrives and populates the conversation
- **THEN** the notice no longer applies to the portion now present

### Requirement: The user chooses how much history to copy at link time
When a device is being linked, the app SHALL ask the user whether to copy full
history or recent history only, and SHALL carry that choice into the history
request. The choice SHALL default to a safe recent-only bound if the user does not
choose.

#### Scenario: User picks full history
- **WHEN** Alice links a new phone and chooses "copy full history"
- **THEN** the history request carries the full-history bound

#### Scenario: User picks recent only
- **WHEN** Alice chooses "recent only"
- **THEN** the request carries the recent-window bound

### Requirement: Unavailable transferred media shows a clear placeholder
The app SHALL show a clear "media unavailable" placeholder when a backfilled message
references a blob that no longer resolves (the server blob has expired past its TTL
or been purged), in the message's position, distinct from a blob that is still
loading. The message's text and position SHALL remain intact.

#### Scenario: Old picture no longer on the server
- **WHEN** a backfilled message references a picture whose blob has expired
- **THEN** the app shows a "media unavailable" placeholder, not an infinite spinner,
  and still shows the message's text and order
