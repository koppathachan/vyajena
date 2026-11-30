## Why

A user who is in a DM and is then re-invited (a re-key: `device-identity: Re-inviting
an existing user`) can never use that DM again. The re-key gives the user a new
identity key and revokes their old device, but the old device's leaf stays in the DM's
tree. Its certificate is signed with the *old* identity key, so it no longer verifies.
A core checks every leaf of a Welcome before it joins (`direct-messages: DM members`),
so the user's new device refuses every Welcome for that DM — and for a DM it refuses
silently: it acknowledges the Welcome, joins nothing, and shows "Waiting for …'s
devices" for good. Re-adding the device (change `dm-welcome-recovery`) does not help:
each new Welcome is built on the same tree with the same dead leaf.

`reinvite-user` already evicts the old leaf from the lobby and from named groups, but
only as part of the *admin's* add. In a DM the committer is the peer, not the admin,
and the DM add evicts nothing. The server only removes a silent leaf after the 7-day
inactivity timeout, and a re-added device asks again only once per start.

Observed in production on 2026-11-30: `thalasserykalaapam` was re-invited on
2026-11-26; their old device was still a leaf in both of their DMs four days later,
and their new phone could not send in either. Reproduced end to end
(`client/tests/reinvite_dms.rs`): the new device logs `refused a Welcome … a
certificate for bob@chat does not verify against the pinned identity key`.

## What Changes

Server only — no proto, client, app or DB-schema change, so cores already installed
are fixed by a server deploy alone.

- **A revoked device's leaf is owed a Remove in every group at once**
  (`group-membership`, new requirement *Revoked devices leave every group*). The
  server issues its external Remove for the leaf of every device a re-key revokes, in
  every open group that device is in, in the registering transaction; and it treats
  any revoked device still in a tree like an inactive one when it reissues Removes —
  after each commit and at every sweep. Cores already commit the server's pending
  Removes (alone, or by reference in an Add), so no new core behaviour is needed.
  The sweep also finds leaves revoked *before* this change, so the deploy heals the
  existing DMs with nobody doing anything.
- **A DM announces a user's device only once that user's revoked leaves have left
  it** (`direct-messages: DM members kept complete`, modified). The `JoinNotice` for
  the new device waits for the commit that removes the old leaf and is sent when the
  server accepts that commit, so the Welcome is never built on a tree the new device
  must refuse.
- **Tests**: server tests for the immediate Remove, the sweep healing a pre-change
  database, the per-epoch reissue and the gated announcement; core tests end to end
  for the production failure and for a DM peer that was offline during the re-invite.

Not in this change (follow-ups, see `design.md`): a core that refuses a DM Welcome
still does so silently, and the DM add in the core still evicts no stale leaf itself.

## Impact

- Affected specs: `group-membership` (new requirement), `direct-messages` (DM members
  kept complete).
- Affected code: `server/src/membership/inactivity.rs`, `server/src/membership/joins.rs`,
  `server/src/messaging/write.rs`, `server/src/messaging/mod.rs`,
  `server/src/devices/mod.rs`; tests `server/tests/revoked_leaves.rs`,
  `client/tests/reinvite_dms.rs`.
- Needs a server deploy. No version bump here (the release is a separate step).
- Stacked on `fix-readd-delivery-fanout`: the re-add that follows the Remove needs
  that fix.
