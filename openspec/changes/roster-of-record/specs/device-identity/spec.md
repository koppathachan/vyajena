## ADDED Requirements

### Requirement: Per-group member pseudonym
A user's per-group pseudonym, `member_ref`, SHALL be a pseudo-random function of the
user's identity secret key and the `group_id`, so the value is deterministic for that
user and group, unlinkable to the same user's ref in any other group, and not
invertible to a username by anyone without the identity key. The identity secret key
lives only on the user's first device (device-identity: User identity key and device
certificates), so that device SHALL derive the ref, using only key material already in
the OS key store and never a password or any server-held secret, and SHALL distribute
each group's ref to the user's other devices over the encrypted own-device channel
(design D2a, Option A). A device that does not hold the identity key SHALL obtain its
user's ref by receiving it over that channel, not by deriving it, and SHALL store it
locally. A re-key (device-identity: Re-inviting an existing user) changes the identity
key and therefore SHALL rotate the `member_ref`, and the roster SHALL be updated to the
new ref in the re-key step so the old and new refs are not linkable. Whichever way a
device obtained the ref, it SHALL present it only with a `MemberRefProof` signed under
its own device auth key (group-roster: Pseudonymous member reference). The first device
derives it, the user's devices prove it under their own keys, and the server never
derives it.

#### Scenario: Deterministic and recomputable
- **WHEN** the device holding the identity key re-derives its `member_ref` for a group
  it belongs to
- **THEN** it computes the same value it presented before, with no server round-trip
  and no stored secret beyond the identity key

#### Scenario: A linked device receives its ref
- **WHEN** a device linked after the group was joined needs its user's `member_ref` and
  does not hold the identity key
- **THEN** it uses the ref distributed to it over the encrypted own-device channel and
  presents it under its own device auth key, never deriving it

#### Scenario: Password is not used
- **WHEN** the first device derives a `member_ref`
- **THEN** it uses the identity secret key and the `group_id` only, never a password or
  a server-held value

#### Scenario: Re-key rotates the ref
- **WHEN** a user is re-invited and their identity key changes
- **THEN** their `member_ref` in every group changes and the roster is updated in the
  re-key step, so the new ref cannot be linked to the old one
