## Context

`Admin.CreateInvite` lets the server make the code and the payload. `Devices.Register`
stores the user, and the server sends the admins' phones a `JoinNotice` naming a device.
`on_join_notice` checks only that the device is not in the lobby yet; `prepare_add_new`
pins whatever identity key the server returns, and `mint_invite_attestation` then signs a
badge for it. No step compares the user with an invite an admin made.

What a phone can already trust without the server: the lobby's MLS tree. Every leaf in it
carries a device certificate checked against a pinned identity key, and the admin set
(`0xF0A1`) is in the group context, which only an admin can change.

## Goals / Non-Goals

**Goals**
- The host alone cannot get anybody into the lobby, nor get a badge for anybody.
- A new phone cannot be led into a false lobby.
- Any member's phone can check any invite, and let the person in.
- For an invited person with the current app, joining feels the same as today.

**Non-Goals**
- An invited person who works with the host. They are in anyway.
- An invite that leaks. Whoever holds it can join first, as today.
- A host that blocks people. It can always refuse service.
- Hiding who is a member.
- A false peer in a new DM Welcome (see Risks).
- Proof that the store app matches the public code.

## Decisions

### D1. A signed key pair per invite, not a shared secret

The admin's phone makes 16 random bytes, the *invite secret*. From it both sides derive,
with HKDF-SHA256 and separate labels:

| Derived | Label | Who sees it |
|---|---|---|
| Ed25519 *invite key* | `vyajena2-invite-key-v1` | public half: the server |
| Invite code | `vyajena2-invite-code-v1` | the server |

```
admin's phone                server                     new phone
  secret ── invite (QR, text, paper) ─────────────────────► secret
  authorization ───────────► stored
                             stored ◄─────────── claim signed with the invite key
  check both ◄── JoinNotice ─┘
  add, then badge
```

- *Rejected: the admin's phone stores the secret and checks a MAC.* Only the phone that
  made the invite could check it. An admin's second phone and the co-admins would be
  stuck, or the secret would have to be copied between them.
- 128 bits, because the public half lets the host test guesses offline.
- The code is derived, so the invite carries one secret, and the host cannot get back
  from the code to the secret.

### D2. The authorization is signed by a device, and the lobby says who may invite

Only a user's first device holds the identity key, but any admin device may invite. So
the inviting device signs with its MLS signature key, under its own context string, and
the checking phone looks up that device's leaf **in its own lobby tree**. The certificate
chain to the pinned identity key was checked when that leaf was added, so nothing is
asked of the server.

Who may invite must not come from the server either. The co-admins of a server are rows in
its database, not lobby admins, and a host could add itself. So the lobby's group context
gets an **inviter list** (extension `0xF0AC`, or the next free id): the user ids whose
invites count, besides the lobby's admin set. Only a lobby admin can change it, and every
member holds the same list at the same epoch. Promoting a co-admin in the app also adds
them to it; demoting removes them, and their open invites stop working.

- *Rejected: make every co-admin a lobby admin.* It would give them more power than the
  owner gave them (removing people, changing admins) only so that their invites work.
- *Rejected: a permit signed by the owner.* A host could hide its withdrawal.

### D3. What is signed

Length-prefixed fields after a context string, encoded once in `protocol/`, as
attestations are.

| Record | Signed with | Fields |
|---|---|---|
| `InviteAuthorization` | inviting device's MLS key | server id, lobby group id, inviter user id and device id, invited user id, invite public key, created, expires |
| `InviteClaim` | invite key | digest of the authorization, invited user id, joiner's identity key, joiner's device id |

The claim names the identity key, so the host cannot move it to another key.

### D4. Any member's phone lets in somebody with a valid invite

Owner, 2026-12-29: invited and accepted means in. It must not depend on one person's
phone being online.

| What the phone sees | What happens |
|---|---|
| Valid authorization and claim | Any member's phone adds the device |
| Neither, and the user is new | A lobby admin sees "waiting": "Compare numbers" or "Refuse" |
| A false one, or a claim for another key | Same, with a warning |
| Valid but run out | Same; a clock may be to blame |
| The invite key was already used for another identity key | Same, with a warning |

**The commit carries the proof.** The adding phone puts both records in the commit's
authenticated data. Every other member, and the server, check them there. So a member can
add exactly one device, and only one an inviter signed for; everything else a member may
commit is unchanged.

**All members must reach the same answer,** or the group splits. So a receiving phone uses
only what every member has at that epoch: the tree, the admin set, the inviter list and
the two records. It does not look at its clock, at its own pins, or at invites it has seen
before. Those are checked by the phone that adds. A receiving phone that knows better (a
key it had pinned differently, an invite used twice) accepts the commit and warns.

**One phone at a time.** The server offers a newcomer to one connected device, first a
lobby admin's, and to the next one after 10 seconds without a commit. Two at once are
harmless: the second gets `STALE_EPOCH`.

There is no plain "Add anyway" for people without a proof. A host that takes over Bob's
name would show up as "Bob is waiting", exactly when the admin expects Bob.

- *Rejected: only admins add.* Joining then waits for an admin's phone, as today.
- *Rejected: the new phone adds itself (MLS external commit).* It needs the group's public
  state from the server, and every member would still have to check the same proof.

### D5. Safety number

SHA-256 over a context string, the user id and the identity key, read as a number and
reduced modulo 10^60: 60 digits in 12 groups of 5 (about 199 bits). Shown on a
person's own profile and on every member's profile, also as a QR code to scan. One number
per person, so it can be read out to several people.

### D6. The joiner checks who let it in

The invite carries the **owner's** user id and identity public key, as the inviting phone
has them pinned. The new phone pins it before it connects. On its first lobby Welcome it
requires that the Welcome is signed by a leaf that
1. verifies under the owner's key from the invite, or
2. verifies under an identity key that carries a badge (attestation) signed by the owner's
   key and not revoked. The badge travels with the Welcome; the server cannot make one.

Finding a real admin in the group proves nothing: KeyPackages are public, so a host could
put a real admin device into a lobby it made itself. A signature by somebody the owner
vouched for does prove it.

So a phone without the owner's badge does not let anybody in; it passes on the offer. The
owner's phone gives a newcomer the badge when it sees the commit with the valid proof.

### D7. One pending invite, several admin phones

Today asking twice returns the same invite. Now only the phone that made it holds the
secret. That phone shows its stored invite again. Any other admin phone is told that an
invite is open and may replace it, which revokes the first.

The secret is kept like a challenge answer, on the inviting phone, and deleted when the
person is added, or the invite is revoked, replaced or has run out.

### D8. Paper invites

The typed code becomes the invite secret: 26 base32 characters in groups, instead of
today's code. The typed fingerprint covers the server's TLS key **and** the owner's
identity key, still 16 characters (80 bits, the present margin). The new phone
fetches the owner's id and key from the server and refuses if the fingerprint does not match.

### D9. After an admin reset, both sides compare numbers

`admin-reset` makes a new admin and announces every member as waiting. The new admin's
phone has no pins and those members have no fresh proof. They go through D4: compare
numbers, one by one. This is slow on purpose: at that moment the new admin has only the
server's word for who anybody is.

The members' side matters as much. The host can run the reset itself and register its own
phone as the admin. Today a member's phone joins that new lobby first and warns after. So
a phone now holds such a Welcome until its owner confirmed the admin's new number.

### D10. Rollout

1. Server first: it stores and forwards the new fields, checks the new commit rule, and
   still serves old apps.

2. Apps next. An **old** admin app keeps adding on the server's word, so the hole is open
   until every admin phone is updated: raise `min_app_version` once the release is out.
3. Invites made by an old app have no proof. They end in the waiting list, or the admin
   makes a new one.

4. **Letting in by any member starts only when every phone in the lobby understands it.**
   MLS refuses the inviter list while one leaf does not support it. The owner's phone
   then asks once "These people may invite: …", since the server's list is not to be
   trusted, and commits it. Until then lobby admins add, and only with a valid proof. A
   co-admin's invite waits for a number comparison until then.

People already in the lobby were added on the server's word. The change does not vouch for
them. After the update the owner should compare numbers with current members once.

## Risks / Trade-offs

- [An admin taps through the comparison without comparing] → the button is enabled only
  after a scan, or after typing four groups the phone picks at random. Fixed groups would
  not do: a host can try keys until ten chosen digits match.
- [A revoked invite is still honoured by a host that hides the revocation] → the phone
  that revoked it does not add; other phones can until it runs out, at most 7 days. The
  revoking phone warns if it happens.
- [A member and the host together can use an invite after it ran out, or twice] → the
  joiner still needs the invite's secret; phones that notice warn, and an admin can remove
  the person.
- [Removed member and host together: the removed person's badge may still look valid to a
  new phone if the host hides the revocation, so they could build a false lobby for a
  newcomer] → removing a user also revokes the badge, but the
  new phone cannot tell if the host hides that. Accepted, and stated in the docs.
- [The channels group still needs an admin's phone: a newcomer is in the lobby at once,
  and sees channels when an admin of that group connects] → a separate change.
- [OpenMLS and the authenticated data of a commit] → tried, it works (see Spike result).
- [An old joiner's app cannot show its number] → they are told to update.
- [App review: a reviewer who takes over the admin seat must re-add members by number] →
  check the review server's flow before release (task 7.5).
- [A false peer in a DM Welcome: a changed key is still taken from the server, with a
  re-trust warning] → known, not fixed here; a separate change.
- [The secret is in a chat app or an e-mail with the invite] → as today for the code.

## Spike result (2026-12-29, OpenMLS 0.9.2, throwaway crate, 3 tests)

- A plain member's Add commit carries 700 bytes set with `set_aad`. The server's
  `PublicGroup` and another member read the same bytes; the newcomer joins from the
  Welcome and all reach the same epoch.
- One changed byte in it makes both the server and the member refuse the commit.
- The inviter list can be set only if `RequiredCapabilities` in the same proposal lists
  it, as `with_admin_set` already does. With one old leaf in the group OpenMLS refuses it
  (`RequiredExtensionNotSupportedByAllMembers`), and once it is set an old app cannot be
  added (`InsufficientCapabilities`).
- After a commit that failed, `aad()` still holds the bytes, and the next message would
  carry them: the core must clear it on every error path.

Two more choices made while writing `protocol/src/invite_proof.rs`:
- Each record is the signed body followed by its signature, parsed strictly by one parser
  in `protocol/`. The proto messages carry these bytes, so what was signed is what is read.
- The paused list (`quiet-devices-self-rejoin`) counts too: otherwise the host could bring
  in a second "Bob" under another key while Bob's phone is paused.

## Decided while building (2026-12-29)

- **No proto messages for the two records.** The fields are plain `bytes` in the encoding
  above, so nothing can be read that was not signed.
- **The joiner asks for its authorization** with `Devices.GetInvite(code)`, without an
  account: the QR code and the paper stay short. A paper joiner gets the owner's id and
  key from the same call and checks them against the fingerprint.
- **The signer's badge is not sent beside the Welcome.** The joiner fetches it with
  `Keys.GetAttestations`; the server can withhold it but not make one.
- **An invite expires at the earlier** of the authorization's time and the server's
  `invite_ttl`. Asking again with the same code is harmless; another code without
  `replace` gets `ALREADY_EXISTS`.
- **"Pinned" was too weak a reason to let somebody in.** A key can be pinned because the
  server named it for a DM. A person is *vouched for* only if a leaf in the lobby proves
  the key, the numbers were compared, or it is this user's own.
- **A named group and the channels group** take a person of this server only if the lobby
  vouches for them. The host could otherwise announce a stranger there.
- **A linked phone takes its own user's key and the owner's from the approval,** not from
  the server.
- **The owner's key never changes on its own.** A lobby or DM Welcome that rests on a new
  one is held. In a group this phone is already in, an admin's commit that brings the
  owner back is accepted, so the group goes on, but the new key only waits as unconfirmed. Found while testing: a host
  that took the admin seat could send a DM Welcome first, have the member's phone replace
  the owner's key with a warning, and then open a false lobby that looked signed by the
  owner.
- **Reading a Welcome uses up its one-time KeyPackage** in OpenMLS, so the core
  checks the signer on a Welcome opened in a transaction it rolls back, and joins that same
  one (change `failed-key-lookup`, D4). A refused Welcome uses its KeyPackage up; a held one
  when the user refuses the new key.
- **A lookup the server does not answer decides nothing** (change `failed-key-lookup`): the
  owner's new key and a member's badge, both needed to judge who signed a Welcome, are asked
  for again on the next connection, with growing waits. The phone neither follows the lobby
  nor calls it false meanwhile. "No such key" stays a refusal. A commit with a valid proof
  needs no lookup of the person it lets in: the proof names the key.
- **What is held is kept on the phone,** the Welcome and all that follows it, and processed
  in order after the confirmation. First it was left with the server, unacknowledged; but
  one acknowledgement covers everything before it, so the next message in any other chat
  lost the Welcome. A refusal deletes it, and that group is ignored from then on.
- **The reviewers' server** works without a change: a reviewer takes the seat, makes a
  lobby and invites. Only members of an earlier reviewer must compare numbers again, both
  ways; nobody needs them for a review.
- **No camera** (owner 2026-12-29: "Keep typing"). Scanning needs a new app dependency. The
  app compares by typing: the four picked groups, or all 60 digits after three wrong
  entries. All 60 typed digits prove as much as a scan.

## Independent review (2026-12-29)

A reviewer who had not written the code found nine gaps; all are closed. The first three
were real ways in, each now with an attack test that fails without its fix:

1. A Welcome for a chat made with the lobby's MLS group id replaced the lobby, because
   OpenMLS stores groups by id. A Welcome's id must be the envelope's, and it takes the
   place of a held group only if it is of the same kind and from somebody known.
2. A removed person's old records were still valid until the invite ran out. A phone that
   sees somebody leave spends the invite they came with.
3. `GetSelf` could call an invited person the owner, which switched the checks of the
   owner's key off. The invite decides now.

The smaller ones: a badge is revoked on every removal, even if this phone has no copy; a
badge is owed only to the person the proof names, and not after a misused invite; the
account class a server gives one phone alone no longer changes how that phone judges a
proven commit; what was kept of a held lobby is not taken out while an own commit waits;
the kept records and envelopes are bounded; people gone from the server leave the waiting
list; an error while looking at a Welcome counts as an unusable one.

**Who left, in the lobby itself** (owner 2026-12-29: "Close it"). A phone that joined after
Bob left did not see him leave, so the host could bring him back through it until his
invite ran out. The inviter list (`0xF0AC`) now also names who left and when, and an
invite made up to then is no proof, on every phone and on the server. An admin's removal
writes the entry in the same commit. If somebody deletes their account, or a member's phone
commits the server's Remove, the next admin's phone that sees it writes it. Entries go
after 8 days.

An admin's removal ends every invite until then. Any other departure ends only the invite
the person came in with, so each phone notes when that one was made. The first version used
the present time there too; the second review found that this killed the new invite of a
person invited again while still in, whose old phone the server has removed first.

- *Rejected: a list of spent invite keys.* The admin's phone would have to know the key
  Bob used; it may have joined after him. The name and the time are always known.
- *Left:* until the owner confirmed the inviters there is no list, and only admins let
  people in; each admin's phone then relies on what it saw. Between somebody leaving on
  their own and the next admin coming online there is no entry. The times come from two
  phones' clocks: an invite made on a phone whose clock runs ahead outlives the removal by
  that much.

**Second review (2026-12-29),** of the parts added after the first. It found no way in. Fixed:
the killed invite above; a removal by a phone whose clock ran ahead; a failed removal that
was recorded all the same; an ended invite that was shown again; what is kept of held
lobbies is limited to 50 MB and always keeps the Welcome; a full waiting list makes room; a
valid proof settles that somebody is a person, not a service. Open, and small: an admin's
Add after a comparison carries no proof, so a phone the server told that this person is a
service refuses it, as today.

## Migration Plan

Server migration: `invites` gains the authorization, `users` the claim, both nullable.
Client migration: open invites with their secrets, used invite keys, and waiting people.
The delta for "Commit authority" is written on top of the change `co-admins`, which is
built but not archived; archive that one first.
Rollback: the fields are ignored by an old server; phones then list newcomers as waiting.

## Owner decisions (2026-12-29)

1. **No valid proof:** the person waits, and the admin compares safety numbers (D4). An
   invite the server already refuses as expired still needs a new invite, as today.
2. **After an admin reset:** the admin and each member compare numbers before the member
   is back in the lobby (D9).
3. **This text,** the code and the attack tests stayed out of the public repository until
   server 0.17.0 was live and app 1.21.0 (36) was with the testers. The owner then chose to
   publish before the store release (2026-12-30): using the gap takes control of the server.

4. **Who lets people in:** any member's phone, if the invite is valid (D4).

5. **Safety numbers are typed,** not scanned.

The owner says every current member's identity is known and easy to check, so the
one-time comparison (task 8.6) is practical.
