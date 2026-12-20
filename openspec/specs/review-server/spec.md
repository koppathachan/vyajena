# review-server Specification

## Purpose
Store reviewers use their own server, never the real group's.

## Requirements
### Requirement: Separate review server
Store reviewers SHALL use a separate server instance, never the real group's: its own
data, keys, TLS pin, bootstrap invite and ids. The two instances share no state.

#### Scenario: A reviewer joins
- **WHEN** the review admin invites `reviewer1` and a store reviewer joins with
  that invite
- **THEN** the reviewer joins the review group, and nothing about the real group
  (members, group name, messages) reaches the reviewer's device

#### Scenario: A real invite on the review address
- **WHEN** someone pastes an invite for the real group but the device dials the
  review server's address
- **THEN** the TLS pin does not match and the core refuses the server
