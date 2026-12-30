## ADDED Requirements

### Requirement: An unsent message always offers Delete
The long-press sheet SHALL offer Delete on every own message that is sending, failed or
out of sync, in every chat, whatever the message shows and also on a device that was
removed. On an own delete still waiting to be sent it SHALL read "Cancel delete". When a
delete queued from the open chat fails, the app SHALL say "Not deleted" with the reason
in plain words. The app enforces this.

#### Scenario: Failed tombstone offers Delete
- **WHEN** Alice, offline, long-presses an own "This message was deleted" that says
  "Not sent" and taps Delete
- **THEN** it leaves her screen at once

#### Scenario: Waiting delete can be cancelled
- **WHEN** Alice, offline, long-presses the tombstone of a delete still sending
- **THEN** the sheet offers "Cancel delete", and tapping it removes the tombstone at
  once

#### Scenario: Delivered tombstone offers none
- **WHEN** Alice long-presses the tombstone of a message whose delete was accepted
- **THEN** the sheet offers no Delete

#### Scenario: A refused delete is said
- **WHEN** Alice deletes a delivered message in her DM with Bob and the server answers
  `REJECTION_REASON_POLICY_VIOLATION`
- **THEN** the app says "Not deleted: the server refused it" and her message stays
