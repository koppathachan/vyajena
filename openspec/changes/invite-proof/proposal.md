## Why

An admin's phone adds a new user to the lobby because the server says so. A test on a
local server (2026-12-29) showed that the host of a server can write an invite into its
own database: a stranger joins with it, an admin's phone adds them with nobody asked,
gives them the "invited" badge, and they read every new lobby message. Invite codes also
sit in the database, so from the code a host could use a real person's invite first.

End-to-end encryption must hold against the server too. Only people an admin invited
may get in, and every phone must be able to check that without trusting the server.

## What Changes

- **Signed invites.** The admin's phone makes a random secret for each invite and signs
  an authorization for its public half. The secret travels only in the invite, never to
  the server.
- **Proof on joining.** The new phone proves it holds the secret and binds the proof to
  its own identity key.
- **Any member's phone lets in somebody with a valid invite,** and every member's phone
  checks the proof for itself. Today only a lobby admin's phone can, so a join waits until
  one is online. No valid proof: nobody is added, no badge is given, and the lobby admins
  see who is waiting.
- **The lobby says who may invite.** A co-admin's invite counts because a lobby admin put
  them on the lobby's inviter list, not because the server says so.
- **Approval by comparing safety numbers** for people without a proof (an old app, an
  invite that ran out, members after an admin reset).
- **The invite names the owner's key,** so the new phone knows the real owner from the
  start and joins only if somebody the owner vouched for let it in.
- **After an admin reset** members' phones wait for their owner to confirm the new admin
  before they join the new lobby. Today they join first and warn after.
- **Paper invites** keep four typed fields; the code gets longer.
- **BREAKING (behaviour):** a new user on an old app is no longer added automatically.
- Wire changes are additive; the lobby gains one group-context extension, set only once
  every phone in the lobby supports it.

**Clearing.** Waits: a person without a valid proof, on the admin's phone. Cleared by:
"Compare numbers and add" or "Refuse", which removes the user. Also waits: a new lobby, on
a member's phone, after an admin reset. Cleared by: confirm or refuse the new admin.

## Capabilities

### New Capabilities
- `invite-proof`: signed invites, the inviter list, the joiner's proof, the check on every phone,
  approval by safety number, and the joiner's check of the lobby.

### Modified Capabilities
- `device-identity`: one pending invite per username, when the asking phone does not
  hold its secret.
- `group-membership`: the automatic add needs a valid proof and is done by any member's
  phone; commit authority gains this one case.
- `key-directory`: the owner's key is never replaced on the server's word, and a
  Welcome changes a lobby or named-group key only when an admin signed it.
- `admin-recovery`: numbers are compared before members are back in the lobby.
- `invite-verified-identity`: the invite badge needs a valid proof; paper invites.

## Impact

`proto/` (one new file, new fields), `protocol/` (new module), `server/` and `client/`
(one migration each), `bridge/`, `app/`, `openspec/config.yaml`
(the commit authority invariant), `docs/architecture-decisions.md`,
`docs/privacy-policy.md` (the server also stores who invited whom, inside the proof, for
as long as the user exists).

**Published with app 1.21.0 (owner, 2026-12-30),** after server 0.17.0 was live and the first
phones had updated. A lobby is protected once every lobby admin's device runs 1.21.
