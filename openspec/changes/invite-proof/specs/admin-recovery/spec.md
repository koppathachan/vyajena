## MODIFIED Requirements

### Requirement: Break-glass re-seeds the admin's lobby
The reset SHALL re-seed the admin-owned system lobby in the same transaction, because
the lobby's only committer is the admin: once the reset revokes the admin's devices, a
recovered admin's new device could neither rejoin nor re-key the existing lobby, and
the stale old leaf would block a fresh one. It SHALL drop the lobby's server state —
its queued envelopes and their deliveries, the OpenMLS public state, the member rows,
the server's pending Removes and the gap notices — and delete the lobby's `mls_groups`
row, so the recovered admin's first `Admin.CreateGroup` seeds a fresh lobby at epoch 0
unobstructed by the old revoked admin leaf or any stale member leaf. It SHALL mark
every lobby member's device as waiting for its first add again (clear `was_member`), so
the server re-announces each non-revoked member (group-membership: Automatic add of new
users) and the recovered admin re-adds it with a fresh Welcome on the member's existing
identity key, once the admin compared that member's safety number (invite-proof: People
without a valid proof wait for the admin). The server SHALL surface these waiting members to the admin when the admin
re-creates the lobby (`Admin.CreateGroup`), not only when an admin device connects, so
recovery does not depend on a manual admin reconnect; this re-announcement SHALL be
idempotent and never announce a device that is already a lobby member. Pre-reset lobby
history is lost for the recovered admin's new device
(history on the lost device is unrecoverable regardless); members keep their own local
history. The reset SHALL NOT touch DMs or named groups. When no lobby exists yet, the
re-seed SHALL be a no-op. The server enforces this.

#### Scenario: Recovered admin re-creates the lobby
- **WHEN** after `admin-reset` the recovered admin registers a new device and calls
  `Admin.CreateGroup`
- **THEN** no existing system lobby blocks it, and the server seeds a fresh lobby at
  epoch 0 with the new admin device as the only member

#### Scenario: Members are re-announced and rejoin
- **WHEN** the recovered admin's device re-creates the lobby
- **THEN** each non-revoked former member is announced as waiting, the admin compares
  its number and adds it, and the member's client shows the re-trust prompt and rejoins
  from the held Welcome once its owner confirmed the admin's new number

#### Scenario: Members surface without an admin reconnect
- **WHEN** the recovered admin's device connected before the lobby existed and then
  calls `Admin.CreateGroup`, so the connect-time waiting announce was missed
- **THEN** `CreateGroup` re-announces the waiting members to the admin, who can add
  them without any manual admin reconnect, and a member already in the lobby is not
  announced again

### Requirement: Admin re-key forces peer re-trust
Each member's client SHALL present a clear safety-number-changed prompt naming the
admin ("⚠️ <admin>'s safety number changed — re-trust?") when the recovered admin's
pinned identity key changes (key-directory: Clients verify the identity chain), and
SHALL NOT treat the admin as a trusted/verified identity until the device owner
confirmed the new safety number, by scanning it or typing
the groups the client asks for (invite-proof: People without a valid proof wait for the
admin). Until then
the client SHALL hold a lobby Welcome that rests on the new key: it SHALL store it, SHALL
NOT join, SHALL NOT pin the key and SHALL send nothing to that lobby. It SHALL keep what
follows the Welcome and process all of it in order once the number was confirmed. A Welcome
to a DM with the recovered admin SHALL be held the same way. DMs and named groups
with other members SHALL go on; when an admin of such a group adds the recovered admin, the
client SHALL accept the commit and keep the new key as unconfirmed only. The owner SHALL be
able to refuse, which discards what was held. Because the recovered admin re-keys, every member still has the
admin's old identity key pinned, so this change is seen by all of them. The client
SHALL NEVER silently auto-accept the changed key as trusted. This confirmation
is the minimum trust handling; the quorum and badge mechanisms are out of scope
(deferred to trust-verification). The client enforces this.

#### Scenario: Member sees the re-trust prompt
- **WHEN** the recovered admin's new device is added to a group a member is in, and
  the member's client learns the admin's new identity key
- **THEN** the member's client holds the Welcome, marks the admin unverified, and shows
  "⚠️ <admin>'s safety number changed — re-trust?"

#### Scenario: No silent auto-accept
- **WHEN** the admin's pinned identity key changes on a member's client
- **THEN** the client does not present the admin as verified until the owner confirmed
  the change, and never auto-accepts it silently

#### Scenario: Alice confirms the recovered admin
- **WHEN** Alice compares the admin's new number and it matches
- **THEN** her client pins the key and joins the lobby from the held Welcome

#### Scenario: Other messages while a lobby is held
- **WHEN** Alice's phone holds the new lobby, receives and acknowledges messages in a DM with
  Bob, and Alice then confirms the admin's number
- **THEN** her phone joins the lobby and shows what was written there meanwhile

#### Scenario: The recovered admin returns to a named group
- **WHEN** Carol, an admin of "Weekend", compared the owner's new number and adds them, and
  Alice did not compare yet
- **THEN** Alice's phone goes on in "Weekend", keeps the owner's old number and shows the
  re-trust prompt

#### Scenario: The host resets the admin by itself
- **WHEN** the host runs `admin-reset`, registers its own phone as the admin, and that
  phone sends Alice's phone a Welcome to a new lobby
- **THEN** Alice's phone does not join and sends nothing there, and Alice sees the
  re-trust prompt
