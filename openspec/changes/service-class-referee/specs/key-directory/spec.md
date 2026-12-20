## MODIFIED Requirements

### Requirement: Identity key lookup
`Keys.GetIdentityKeys` SHALL take a list of user ids and return each user's
current identity public key and account class (`UserIdentityKey.account_class`),
consuming no KeyPackages. The server SHALL serve its non-revoked service account
like a user, with `ACCOUNT_CLASS_REFEREE`, and every user with
`ACCOUNT_CLASS_USER`. The server SHALL reject the
call with `NOT_FOUND`, returning nothing, if any listed user id is unknown or
has no non-revoked device.

#### Scenario: Learning keys without a KeyPackage
- **WHEN** Carol joins from a Welcome and looks up the identity keys of Alice
  and Bob
- **THEN** the server returns both keys and Alice's and Bob's devices keep all their
  one-time KeyPackages

#### Scenario: Unknown user in the list
- **WHEN** a device looks up `alice@chat` and an unknown `zed@chat`
- **THEN** the server rejects the call with `NOT_FOUND`

#### Scenario: Looking up the referee
- **WHEN** `refereed` on the game server `game` looks up `referee@game`, that
  server's service account, and Carol on the chat server looks up `alice@chat` and
  `referee@game`
- **THEN** the game server returns the referee's key with `ACCOUNT_CLASS_REFEREE`,
  and the chat server returns Alice's key with `ACCOUNT_CLASS_USER` and the
  referee's vouched key with `ACCOUNT_CLASS_REFEREE`
