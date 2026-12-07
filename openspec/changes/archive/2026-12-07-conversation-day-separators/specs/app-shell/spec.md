## ADDED Requirements

### Requirement: Conversation day separators
The conversation screen SHALL insert a centered day-separator header into the
message list whenever the calendar day changes between consecutive messages (and
before the first message), labelled relative to today — "Today", "Yesterday", the
weekday name for a day within the past week, otherwise the full date — and each
message SHALL keep showing only its clock time in its footer. The separators SHALL
coexist with the unread "New messages" divider, and SHALL be derived in the app from
the same relative-date logic the chats list uses (`time_text.dart`), with no change
to message ordering, grouping, the wire, the server or the core. The app enforces
this.

#### Scenario: A header appears when the day changes
- **WHEN** Alice opens a DM with Bob whose messages span yesterday and today
- **THEN** a "Yesterday" header precedes yesterday's messages and a "Today" header
  precedes today's, and each message bubble shows only its clock time

#### Scenario: Weekday and full-date labels
- **WHEN** a conversation contains a message from three days ago and one from three
  weeks ago
- **THEN** the three-days-ago block is headed by its weekday name (e.g. "Monday") and
  the three-weeks-ago block by its full date (e.g. "12 Nov")

#### Scenario: Coexists with the unread divider
- **WHEN** Alice reopens a conversation with unread messages received earlier today
- **THEN** a "Today" day separator and the "New messages" unread divider both appear
  in the list, each in its place
