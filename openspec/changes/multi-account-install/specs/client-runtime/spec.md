## ADDED Requirements

### Requirement: Several servers in one install
The core SHALL let one install join more than one server. Each joined server SHALL
have its own identity key, store, keystore entries, TLS pin and queued sends, and
SHALL share none of them with another server. Joining from an invite to a new server
SHALL add that server and leave every other joined server unchanged. Logging out of,
or deleting the account on, one server SHALL clear only that server's state. The
client enforces this.

#### Scenario: Second server joined
- **WHEN** Alice is on `chat.example.org` and joins `family.example.org` with an invite
  in the same install
- **THEN** both servers are listed, each with its own identity, and her chats on
  `chat.example.org` are unchanged

#### Scenario: Log out of one server
- **WHEN** Alice logs out of `family.example.org`
- **THEN** that server's state is wiped, and her identity and chats on
  `chat.example.org` stay intact
