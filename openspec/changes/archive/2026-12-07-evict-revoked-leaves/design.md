## Context

Diagnosis, 2026-11-30, from a production database snapshot and a live device:

- The DM between the admin and the re-keyed user held four leaves: the admin's two
  devices, the user's current device, and the user's old device — revoked on the
  re-key four days earlier and never removed.
- The old device's certificate fails verification against the user's current identity
  key; the three live devices verify.
- The user's phone acknowledged each re-add Welcome and never reported a refusal with
  a sequence number: the only path in the core that does this is a DM Welcome that
  fails the leaf check (`on_welcome`, "Nothing to ask the server for").
- Only that one user's two DMs were in this state (2 of 27 groups).

## Decisions

### D1. The server, not the committing core, gets the dead leaf out

The fix has to work for cores that are already installed: the committer in a DM is
the peer's phone, which the owner cannot update on demand. Cores already commit the
server's pending Removes — `CommitServerRemovesIn` on their own, or by reference when
they stage a DM add — because inactivity uses the same path in DMs
(`direct-messages: Inactivity across groups`). So the server issuing the Remove is
enough, and a deploy fixes existing installs.

Alternative rejected: evict stale leaves in the core's DM add (as `reinvite-user`
does for the lobby and named groups). It is correct, but needs a new app on every
peer and does nothing for a peer that never updates. It stays a sensible follow-up as
a second line of defence.

### D2. "Revoked and still in a tree" is the rule, not "re-keyed"

The Remove is owed for any revoked device that still has a leaf, whatever revoked it.
One query (`inactivity::needing_proposal`) drives both the reissue after each commit
and the sweep, so there is no second code path to keep in step, and the sweep heals
databases from before this change. A revoked device never returns, so unlike an
inactive one it is not put in `inactive_devices` (nothing to re-add, no queue to
drop — `active_members` already skips it).

This also covers the lobby window `reinvite-user` leaves open: between the re-key and
the admin accepting the new key, the old leaf sits in the lobby tree and any Welcome
built there would be refused by a joiner. `reinvite-user` says "No server-issued
external Remove is required for this path"; that remains true — the admin's add still
evicts the leaf itself when it gets there first — the server's Remove is an addition,
and the admin's add takes it by reference when it is pending (`stale_leaves` skips
leaves already pending removal).

### D3. The re-key issues the Remove in its own transaction

Waiting for the next sweep (up to 60 s) would leave a window in which the new device
is announced and added before the Remove exists. Issuing it while registering puts
the proposal in every member's queue before anything about the new device happens.

### D4. A DM does not announce a device while its user's revoked leaf is there

D3 makes the order right in practice; D4 makes it certain. `joins::dm_needing` leaves
out the devices of a user who still has a revoked leaf in that DM, and the commit
that removes a leaf from a DM re-evaluates the DM's notices. Without the gate a core
that handles a `JoinNotice` before it has drained its queue could still build the
Welcome on the old tree, and the new device would refuse it silently.

The re-add of a stuck device (`Keys.RequestReadd`) is not gated: its `RejoinNotice`
comes with the server's Remove of the stuck leaf, and the re-adding core commits all
pending Removes — the dead leaf's too — with the Add.

## Healing the existing production DMs

After the deploy, with no action by the owner:

1. The first sweep (within 60 s) issues the Remove of the old leaf in both DMs.
2. The peer's phone commits it the next time it is connected.
3. The re-keyed user's phone still holds no local group for the DM; on its next start
   it asks to be re-added (`dm-welcome-recovery`), the peer re-adds it, and this time
   the Welcome's tree verifies.

Step 3 needs one app start on the user's phone after step 2; nothing can be done
about that from the server, which cannot know a Welcome was refused.

## Follow-ups (not in this change)

- The core refuses a DM or named-group Welcome silently. It should at least be
  visible (an event / the admin's feed); whether it should also ask for a re-add is
  an owner decision, since without D2 it would loop.
- Defence in depth in the core: evict stale leaves in the DM add (D1 alternative).
