## ADDED Requirements

### Requirement: Per-group member pseudonym
A device SHALL derive its user's per-group pseudonym, `member_ref`, as a pseudo-random
function of the user's identity secret key and the `group_id`, so the value is
deterministic for that user and group, unlinkable to the same user's ref in any other
group, and not invertible to a username by anyone without the identity key. The
derivation SHALL use only key material already in the OS key store (device-identity:
User identity key and device certificates); it SHALL NOT use a password or any
server-held secret. A re-key (device-identity: Re-inviting an existing user) changes
the identity key and therefore SHALL rotate the `member_ref`, and the roster SHALL be
updated to the new ref in the re-key step so the old and new refs are not linkable. A
device SHALL present the ref only with a `MemberRefProof` signed under its identity key
(group-roster: Pseudonymous member reference). The core derives and proves it; the
server never derives it.

#### Scenario: Deterministic and recomputable
- **WHEN** a user's device re-derives its `member_ref` for a group it belongs to
- **THEN** it computes the same value it presented before, with no server round-trip
  and no stored secret beyond the identity key

#### Scenario: Password is not used
- **WHEN** the core derives a `member_ref`
- **THEN** it uses the identity secret key and the `group_id` only, never a password or
  a server-held value

#### Scenario: Re-key rotates the ref
- **WHEN** a user is re-invited and their identity key changes
- **THEN** their `member_ref` in every group changes and the roster is updated in the
  re-key step, so the new ref cannot be linked to the old one
