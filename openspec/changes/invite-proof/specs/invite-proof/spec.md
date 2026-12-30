## ADDED Requirements

### Requirement: Invites are authorized by an admin's device
An admin device that creates an invite SHALL draw a 16-byte random invite secret and
derive from it, with HKDF-SHA256 under separate labels, the Ed25519 invite key and the
invite code. It SHALL sign an `InviteAuthorization` with its MLS signature key over a
context string and the server id, the lobby group id, its own user id and device id, the
invited user id, the invite public key, the creation time and an expiry of 7 days. The
labels, the context string and the encoding SHALL live once in `protocol/`.
`Admin.CreateInvite` SHALL carry the code and the authorization. The secret SHALL NOT be
sent to the server, logged or handed to Dart except inside the invite to be shared. The
client enforces this; the server stores and forwards the authorization.

#### Scenario: Alice invites Bob
- **WHEN** Alice's phone, an admin device, creates an invite for `bob@chat`
- **THEN** the server holds a code and an authorization for `bob@chat`, and no byte the
  phone sent contains the invite secret

#### Scenario: Alice's second phone invites
- **WHEN** Alice's tablet, which does not hold her identity key, creates an invite
- **THEN** it signs the authorization with its own MLS signature key, and another admin's
  phone accepts it

### Requirement: The invite carries the secret and the owner's key
The invite payload SHALL carry, beside its present fields, the invite secret and the
owner-admin's user id and identity public key, as the inviting device has them pinned.
The inviting device SHALL put them in itself
and SHALL ignore any such value in a server's answer. The joining device SHALL pin the
owner-admin's key from the payload before it connects.

#### Scenario: The server suggests an owner
- **WHEN** the server's answer to `Admin.CreateInvite` holds a payload that names another
  identity key as the owner-admin's
- **THEN** the inviting phone shares an invite with the key it has pinned and drops the
  server's value

### Requirement: The joining device proves it holds the invite
A device that registers with an invite secret SHALL send an `InviteClaim` in
`Devices.Register`, signed with the invite key over a context string, the digest of the
authorization, the invited user id, its new identity public key and its device id. The
Server SHALL store the claim and SHALL send it with the authorization in every
`JoinNotice` for a device of that user. The server MAY refuse a claim that does not
verify, but no client SHALL rely on it.

#### Scenario: Bob joins
- **WHEN** Bob's phone registers from Alice's invite
- **THEN** the `JoinNotice` for it carries Alice's authorization and a claim that names
  Bob's identity key

#### Scenario: The invite secret stays with Bob
- **WHEN** Bob's phone registers
- **THEN** no byte it sent to the server contains the invite secret or the private invite
  key

### Requirement: The lobby names who may invite
The lobby's group context SHALL carry an inviter list: the sorted, unique user ids whose
invites count besides those of its admin set. Only a lobby admin's commit SHALL change it.
The app SHALL offer to add a user to it when the owner-admin promotes them, and SHALL
remove them when they are demoted. The first list SHALL be committed only after the owner
confirmed the names on their device; the server's list SHALL NOT be taken over silently.
The server and every client SHALL reject a commit that sets the list while a leaf does not
support it.

The list SHALL also name who left the lobby, each with a time up to which their invites are
void. The commit of an admin's device that removes a person SHALL set it to that moment. For
anybody who left otherwise, an admin's device SHALL add them as soon as it sees that, with
the time at which the invite they came in with was made, or the time they came if it does
not know the invite: a newer invite they hold already still counts. Nothing is recorded for
people who were in the lobby before invites were signed. An entry SHALL stay for at least
the lifetime of an invite. A new invite for a person SHALL be younger than their entry, and
an open one that is not SHALL be replaced.

#### Scenario: A co-admin's invite counts
- **WHEN** Carol is on the lobby's inviter list but not in its admin set, and Bob joins
  from her invite
- **THEN** Bob is added automatically

#### Scenario: The host makes itself a co-admin
- **WHEN** the host writes a user into the server's co-admin table and that user invites
  Eve
- **THEN** no phone accepts the invite, because the user is not on the lobby's list

#### Scenario: A demoted co-admin
- **WHEN** Carol invited Erin, is taken off the list, and Erin then joins
- **THEN** no phone adds Erin automatically

#### Scenario: One old app in the lobby
- **WHEN** Dan's phone does not support the list and the owner confirms the names
- **THEN** nothing is committed and the owner is told that Dan must update first

### Requirement: Every device checks the proof itself
A proof SHALL be valid only if, against the lobby state at the epoch of the commit:
- the authorization names this server, this lobby and the invited user, and verifies
  under the MLS signature key of the inviting device's leaf, whose user is in the lobby's
  admin set or on its inviter list;
- the claim verifies under the invite public key and names the digest of this
  authorization, the user, the device, and the identity key its certificate verifies under;
- the lobby does not say that the user left at or after the time the authorization was made;
- no leaf in the lobby, and no device on its paused list, belongs to that user under
  another identity key.

Before it adds a device on a proof, the adding device SHALL also check that the
authorization has not expired and that it did not itself see the invite revoked, its key
used for another identity key, or the person who used it leave the lobby. A device that receives the commit SHALL NOT refuse it for
these reasons, nor for a key it had pinned differently: it SHALL accept, take the identity
key from the claim, and warn. If a proof is not valid, a device SHALL add nothing and pin
nothing, and SHALL mint no attestation. The rule SHALL live once in `protocol/`.

#### Scenario: The host makes up an invite
- **WHEN** the host writes an invite for `eve@chat` into the server's database, a phone
  registers with it, and the server offers it to the phones in the lobby
- **THEN** no phone adds it or mints a badge, Eve's phone receives no Welcome, and Eve
  appears on the lobby admin's phone as waiting

#### Scenario: The host uses Bob's code first
- **WHEN** the host reads Bob's invite code from the database and registers its own phone
  as `bob@chat`, without the invite secret
- **THEN** no phone adds it, and Alice's phone warns that this "Bob" did not come with an
  invite

#### Scenario: A claim moved to another key
- **WHEN** the server sends Bob's authorization and claim with a device certified by
  another identity key
- **THEN** the claim does not name that key and no phone adds it

#### Scenario: One invite, two people
- **WHEN** Alice's phone saw Bob join, and the server then offers another identity key with
  a valid claim from the same invite
- **THEN** Alice's phone adds nothing and warns

#### Scenario: A removed person's old invite
- **WHEN** the admin removed Bob, and the server restores his account and offers his old
  authorization and claim to the phones that saw him leave
- **THEN** none of them adds him, and he appears on the admin's phone as waiting

#### Scenario: A phone that never saw Bob
- **WHEN** Carol joined after Bob was removed or had left, no admin is online, and the
  server offers Bob's old records to Carol's phone
- **THEN** her phone does not add him, and no other phone would accept it

#### Scenario: Bob is invited again
- **WHEN** Bob was removed and the admin makes a new invite for him
- **THEN** a phone that did not know him before lets him in with it

#### Scenario: Bob is invited again while he is still in
- **WHEN** the admin makes a new invite for Bob, who is in the lobby, and his old phone is
  removed because the new one registered
- **THEN** the new invite still counts, and his first one does not

#### Scenario: Clocks differ
- **WHEN** Carol's phone adds Bob an hour before his invite runs out, and Dan's phone, whose
  clock is a day fast, receives the commit
- **THEN** Dan's phone accepts it and stays in the lobby

### Requirement: Any member's device lets in an invited person
A lobby member's device SHALL add a device with a valid proof, without asking its user,
once the lobby carries an inviter list. Its user SHALL be the owner-admin or carry the
owner-admin's badge; another device passes the offer on. Until the list is set, only a
lobby admin's device SHALL add. It SHALL send one commit with exactly one Add, the
proof in the commit's authenticated data, and the Welcome in the same envelope. What the
server wants removed goes in a commit before it. The server
SHALL offer a newcomer to one connected lobby device at a time, a lobby admin's first, and
to the next after 10 seconds without a commit. The owner-admin's device SHALL mint the
newcomer's badge when it sees a commit with a valid proof, whoever sent it, and SHALL
revoke a user's badge when it sees that user removed.

#### Scenario: No admin is online
- **WHEN** Bob accepts Alice's invite while only Carol, an ordinary member, is connected
- **THEN** Carol's phone adds Bob, he can read and write in the lobby, and Carol was not
  asked anything

#### Scenario: Nobody is online
- **WHEN** Bob accepts his invite and no lobby device is connected
- **THEN** Bob's app says that he gets in as soon as somebody in the lobby is online, and
  the first one that connects adds him

#### Scenario: A member without an invite for them
- **WHEN** Carol's modified app commits an Add of Eve without a valid proof
- **THEN** the server rejects it with `POLICY_VIOLATION`, and so would every phone

#### Scenario: Two phones at once
- **WHEN** Carol's and Dan's phones both commit Bob's Add in the same epoch
- **THEN** one commit is accepted, the other gets `STALE_EPOCH` and is dropped, and Bob is
  in once

#### Scenario: The badge follows
- **WHEN** Carol's phone added Bob and the owner-admin's phone connects later
- **THEN** it checks the proof in the commit and mints Bob's badge

### Requirement: People without a valid proof wait for the admin
A lobby admin's device SHALL list every user waiting for want of a valid proof, with the
reason, and SHALL offer exactly two actions: compare safety numbers and add, or refuse.
Adding SHALL be possible only after the admin's device scanned the person's number, or
the admin typed the four groups of it that the device picked at random for this
comparison, or typed all 60 digits, and it matches the key that will be added. After three
wrong entries only scanning or typing all digits SHALL be offered. If the
server then returns another key, the device SHALL add nothing. Refusing SHALL call
`Admin.RemoveUser`. The entry SHALL disappear when the person is added, refused or gone.

#### Scenario: Carol has an old app
- **WHEN** Carol joins from an invite with an app that sends no claim
- **THEN** Alice sees "Carol is waiting" with the reason, and Carol is not in the lobby

#### Scenario: Alice compares numbers
- **WHEN** Alice scans the safety number on Carol's phone and it matches
- **THEN** Alice's phone adds exactly that key to the lobby

#### Scenario: The number does not match
- **WHEN** the scanned number differs from the waiting key's number
- **THEN** the phone adds nobody and says that this is not Carol's phone

#### Scenario: A key made to look alike
- **WHEN** the host presents a key whose number shares some groups with Carol's real one
- **THEN** the phone asks for groups it picks only then, and the entry does not match

#### Scenario: Alice refuses
- **WHEN** Alice taps "Refuse"
- **THEN** the user is removed on the server and the entry disappears

### Requirement: Safety numbers can be compared
The app SHALL show a 60-digit safety number, as numbered groups, on the user's own
profile and on each member's profile; it MAY also show and scan it as a QR code. It SHALL be computed in the core from the user id
and the pinned identity key, by one function in `protocol/`. The own number SHALL come
from the device's own certificate chain, never from the server.

#### Scenario: Alice and Bob compare
- **WHEN** Bob reads out the number on his own profile and Alice opens Bob's profile
- **THEN** the two numbers are the same if and only if Alice's phone holds Bob's key

### Requirement: A new device checks who let it in
A device that joined from an invite with the owner-admin's key SHALL accept its first lobby
Welcome only if it is signed by a leaf that verifies under that key, or under an identity
key bound by an attestation that verifies under that key and is not revoked. The server
SHALL hand out that attestation to the device (`Keys.GetAttestations`). A device that held
a lobby before SHALL also accept one signed by an admin of that lobby under the key the
lobby proves. Otherwise the device SHALL not join, SHALL
send nothing, and SHALL tell the user to ask for a new invite. The client enforces this.

A Welcome SHALL never replace a group the device holds under the same MLS group id with
another kind of group, nor be followed if its group id is not the envelope's. Who the
owner is SHALL come from the invite or the link approval; the server's word for it SHALL
count only for a device that has neither.

#### Scenario: The host makes a false lobby
- **WHEN** the host builds a lobby that contains the owner's real KeyPackage and names the
  owner as admin, and sends Bob's new phone a Welcome signed by its own leaf
- **THEN** Bob's phone refuses it, and no message it sends reaches that lobby

#### Scenario: A member lets Bob in
- **WHEN** Carol, whose key carries the owner's badge, adds Bob
- **THEN** Bob's phone verifies the badge under the key from his invite and joins

#### Scenario: A false key for the owner
- **WHEN** the server names another identity key for the owner than the invite did, with a
  badge for its own leaf signed by that key
- **THEN** Bob's phone keeps the key from the invite and does not join

#### Scenario: A message under a false key for the owner
- **WHEN** the host takes the admin seat with its own key and starts a DM with Bob before it
  opens a lobby
- **THEN** Bob's phone keeps the owner's key, shows no message from that DM, and holds the
  lobby until he compared the number

#### Scenario: A chat with the lobby's id
- **WHEN** the host has a stranger make a named group with the MLS group id of the lobby and
  sends Bob's phone its Welcome
- **THEN** Bob's phone ignores it, and his lobby messages still go to the lobby only

#### Scenario: The server calls Bob the owner
- **WHEN** Bob registers with Alice's invite and the server says he is the admin
- **THEN** his phone still takes Alice for the owner

#### Scenario: A phone linked by Bob
- **WHEN** Bob links his tablet and the server names another identity key for him
- **THEN** the tablet takes Bob's key and the owner's from the approval his phone made
