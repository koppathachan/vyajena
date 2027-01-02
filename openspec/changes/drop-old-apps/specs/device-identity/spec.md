## ADDED Requirements

### Requirement: Link approval carries the keys
The approval an identity device shows to a new device SHALL carry the user's identity
public key, and the owner-admin's user id and key if the approving device knows them. A
new device SHALL refuse an approval without the user's key and SHALL NOT ask the server
for it. Refusing SHALL leave the new device's link request as it was, so a fresh approval
can be entered. The client enforces this.

#### Scenario: Bob links his tablet
- **WHEN** Bob's phone approves his tablet and the server names another identity key for
  Bob
- **THEN** the tablet takes the key from the approval

#### Scenario: An approval from an outdated app
- **WHEN** the approval Bob enters on his tablet holds no identity key
- **THEN** the tablet refuses it before it connects, and accepts the next one from his
  updated phone

## MODIFIED Requirements

### Requirement: At most one pending invite per username
`Admin.CreateInvite` SHALL NOT create a second unused invite for a username that
already has an unused, unrevoked, unexpired invite. When one with another code exists, the
server SHALL refuse the call with `ALREADY_EXISTS` unless it asks to replace the open
invite; it then SHALL revoke the open invite
and create the new one in one transaction. A call with the code of the open invite SHALL
return that invite. The server enforces this. The device that
made an invite SHALL show it again from its own store, without a call; another admin
device SHALL tell its user that an invite is open and offer to replace it. A bootstrap invite, a used invite, a revoked invite, and an expired
invite do not count as a pending invite for this purpose.

#### Scenario: A repeated call
- **WHEN** an admin device calls `Admin.CreateInvite` for `bob` twice with the same code
- **THEN** the second call returns the same invite as the first, and
  the server holds one unused invite for `bob`, not two

#### Scenario: A fresh invite after the first is used
- **WHEN** `bob`'s first invite has been used (he registered) and the admin calls
  `Admin.CreateInvite` for `bob` again
- **THEN** the server behaves as before (it may refuse because the user now exists,
  or mint a new invite if the user was removed); the pending-invite guard does not
  apply because the first invite is no longer pending

#### Scenario: The same phone shows its invite again
- **WHEN** Alice asks for an invite for `bob` on the phone that made the open one
- **THEN** it shows the same invite, with the same secret, and calls nothing

#### Scenario: Another admin phone replaces the invite
- **WHEN** Alice's tablet asks for an invite for `bob`, whose open invite was made on her
  phone, and she confirms the replacement
- **THEN** the first invite is revoked and one new invite is open
