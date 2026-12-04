## ADDED Requirements

### Requirement: A newly linked device shows it has no earlier history
When a device is linked to an existing account, the app SHALL make clear that
messages from before the device was linked are not on it, rather than present a
silently empty conversation. The app enforces this. This is the floor that holds
under every history approach, including the case where no other device of the user
is online to supply history; whether earlier history is backfilled at all is an
open decision (see `design.md`). A device re-added after inactivity already shows
its own "messages were not kept" notice (group-membership: Automatic re-add) and
is out of scope here.

#### Scenario: Freshly linked tablet shows the notice, not a blank chat
- **WHEN** Alice links her tablet to her account and opens the lobby
- **THEN** the lobby shows a notice that messages from before the tablet was
  linked are not on it, so the empty history is explained rather than looking like
  an error

#### Scenario: Notice is only on the newly linked device
- **WHEN** Alice's original phone opens the same lobby
- **THEN** it shows its full history and no such notice
