# device-history-sync Specification

## Purpose
How a newly linked device gets the history and state its user's other devices already hold.
## Requirements
### Requirement: Profiles reach a new device from its own
A source device answering a lobby `HistoryRequest` MUST put every profile it holds
(display name, about, pet and its shared band, no-games setting), each with the
user it belongs to, in the first chunk's `HistoryPayload.profiles`. The joining
device MUST store a backfilled profile only for a user it holds no profile for
yet, since a profile it already holds came from that user's own device. It
accepts them only from a bundle that passed the existing checks (sealed to its
request, signed by a device of its own user). The client enforces this.

#### Scenario: Alice's canary on a new laptop
- **WHEN** the admin's phone holds Alice's profile with display name "Ali" and a
  shared canary, Alice is offline, and the admin links a laptop
- **THEN** the laptop shows "Ali" and the healthy canary once the phone's lobby
  backfill arrives, without waiting for Alice's devices

#### Scenario: A live profile wins
- **WHEN** the laptop already received Bob's profile from Bob's device before the
  backfill arrived
- **THEN** the backfilled copy of Bob's profile is ignored

