## ADDED Requirements

### Requirement: Game card by time
A game card SHALL be dated by the server's accept time, and SHALL sit below any
message right after it whose sender stamped an earlier time. The app enforces
this.

#### Scenario: Result card dated today
- **WHEN** a game finishes today on a device whose sender clock says yesterday
- **THEN** the card sits under "Today", not "Yesterday"

#### Scenario: Card below an earlier picture
- **WHEN** a game card is stored just before a picture its sender stamped earlier
- **THEN** the picture shows above the card

### Requirement: Failed send is readable
A failed own message SHALL say "Not sent:" with the reason in plain words, in the
bubble's own text colour, and tapping it SHALL open the sheet with Retry, which sends
the text again and clears the failed one, and Delete, which removes it. The app enforces this.

#### Scenario: Policy rejection
- **WHEN** the server rejects a message as a policy violation
- **THEN** the bubble reads "Not sent: the server refused it" and a tap offers Delete

### Requirement: Picture viewer has no seam
The picture viewer SHALL draw no border under its top bar. The app enforces this.

#### Scenario: Viewer open
- **WHEN** a picture opens full screen
- **THEN** no line crosses it
