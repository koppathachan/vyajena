Order matters: proto, shared rules, server, core, app. Every test names its requirement
(`// spec: <capability>/<title-slug>`).

## 1. Contract

- [x] 1.1 Settle with the owner where the fix is built without a public branch, and how CI
  runs there: in a local worktree, checked by hand; CI runs once it is published
- [x] 1.2 Spike, thrown away afterwards: an OpenMLS commit with the two records in its
  authenticated data, readable by the server and every member; a context extension set
  once every leaf supports it. Record the result in `design.md`
- [x] 1.3 The two records as `bytes` fields in `protocol/`'s one encoding (no proto messages)
- [x] 1.4 New fields: `CreateInviteRequest` (code, authorization, replace),
  `InvitePayload` (secret, owner id, owner key), `RegisterRequest` (claim),
  `JoinNotice` (authorization, claim); a call by which a paper joiner fetches the
  owner's id and key and the authorization for its code; the user's and the owner's key in
  a link approval; a new protocol version
- [x] 1.5 `cargo run -p pbgen`; `buf lint` and `buf breaking` clean

## 2. Shared rules (`protocol/`)

- [x] 2.1 Module `invite_proof`: derivation, both signed encodings, checks with one error
  per reason; tests with fixed vectors, and one changed byte per field refused
- [x] 2.2 Safety number, its text form and its QR content; fixed vectors
- [x] 2.3 The inviter list's one encoding, and the commit authority rule with the proof as
  its one new case; a test that the answer depends on nothing but the lobby's state
- [x] 2.4 The paper fingerprint over the TLS pin and the owner

## 3. Server

- [x] 3.1 Migration: authorization on `invites`, claim on `users`
- [x] 3.2 `CreateInvite` with authorization and replacement; old apps unchanged
- [x] 3.3 `Register` stores the claim; `JoinNotice` carries both, also on reconnect and
  after `CreateGroup`; account removal deletes them
- [x] 3.4 The commit rule and the inviter-list gate; offer a newcomer to one device at a
  time
- [x] 3.5 The paper joiner's call, limited like `Register`

## 4. Core: inviting and letting in

- [x] 4.1 Client migration: open invites with secrets, used invite keys, waiting people
- [x] 4.2 Create, show again, replace and revoke an invite; delete secrets when done
- [x] 4.3 Check the proof before any pin, add or badge, on every path that adds a user
  the lobby does not vouch for (`JoinNotice`, `add_user`, accepting a changed key)
- [x] 4.4 Let in on an offer from any member's phone; accept such a commit from others,
  take the key from the claim, warn where this phone knows better; the owner's phone mints
  the badge
- [x] 4.5 The inviter list: first confirmation, promote, demote, blocked by an old app
- [x] 4.6 Waiting people: list, approve by safety number, refuse

## 5. Core: the joiner's side

- [x] 5.1 Pin the owner's key from the invite; send the claim; paper invites
- [x] 5.2 Check the first lobby Welcome: its signer is the owner or holds the owner's badge
- [x] 5.3 Hold a lobby Welcome that rests on a changed admin key; confirm or refuse
- [x] 5.4 Take a changed key from a lobby or named-group Welcome only if an admin signed it

## 6. Attack tests, kept for good

Each plays a dishonest host against the real core, and each must fail without the fix.

- [x] 6.1 An invite written into the server's database: no Welcome, no badge, nothing read
- [x] 6.2 The host uses Bob's code before Bob does
- [x] 6.3 A claim moved to another key; one invite used for two keys; an expired
  authorization; a demoted co-admin's authorization; an authorization for another lobby
- [x] 6.4 A false lobby with Alice's real KeyPackage
- [x] 6.5 A member adds somebody without a proof, adds two, or adds and removes; a user the
  host made co-admin; every member's phone gives the same answer with a wrong clock and
  with different pins
- [x] 6.6 No admin online: a member's phone lets Bob in and he reads and writes
- [x] 6.7 A false key for the owner, for a member, and in a paper invite
- [x] 6.8 The host resets the admin and invites members into its own lobby
- [x] 6.9 The channels group: a person who is waiting is in neither group
- [x] 6.10 A search of all bytes the phones sent: no invite secret
- [x] 6.11 From the review: a chat with the lobby's id, a removed person's old invite, and
  a server that calls an invited person the owner
- [x] 6.12 The lobby names who left: a phone that joined later keeps them out, also if they
  left by themselves; a new invite works, also for somebody still in

## 7. App

- [x] 7.1 Bridge calls and types; bindings regenerated
- [x] 7.2 Waiting list with reasons, compare (scan or type) and refuse; safety number on
  own and member profiles; replace an open invite; the longer paper code; widget tests
- [x] 7.3 The owner confirms who may invite; a newcomer sees "waiting for somebody to be
  online"
- [x] 7.4 The held lobby after an admin reset: confirm by number or refuse; widget tests
- [x] 7.5 The review server's flow: a reviewer takes the admin seat and a member is added
  again
- [x] 7.6 On a simulator: invite, join, and a refused stranger

## 8. Finish

- [x] 8.1 `docs/architecture-decisions.md` (the first-sight risk is narrowed),
  `docs/privacy-policy.md` and `app/store/privacy.md`
- [x] 8.1b The published web page of the privacy policy (another repository), with the
  release
- [x] 8.2 `openspec/config.yaml`: the commit authority invariant gets this one case
- [x] 8.3 Workspace tests, clippy, `openspec validate invite-proof --strict`
- [x] 8.4 Independent review of `protocol/src/invite_proof.rs` and the checks in sections
  4 and 5 by someone who did not write them
- [ ] 8.5 Release: server, then apps, then raise `min_app_version` (each on the owner's go)
- [ ] 8.6 The owner compares safety numbers with the current members once
