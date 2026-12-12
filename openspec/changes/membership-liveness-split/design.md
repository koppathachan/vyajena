# Design — membership-liveness-split

## D1. Three concepts, kept apart

| Concept | Means | Lives in | Mutated by |
|---|---|---|---|
| Membership | who is in the group | MLS tree (`mls_members`) + intent (change `roster-of-record`) | explicit add / remove / re-key only |
| Deliverability | can the server reach this device now | `inactive_devices`, queue state | liveness (connect, queue fullness) |
| Validity | does this leaf's cert still verify | `devices.revoked_at` | revoke / re-key |

Today inactivity (a deliverability fact) drives a Remove (a membership change). This
change severs that edge. Deliverability and validity keep their own tables; only
validity (revoke/re-key) and own-leaf rotation may shrink the tree.

```mermaid
flowchart TD
  A[device stops connecting] --> B{why?}
  B -->|offline / full queue| C[mark undeliverable]
  C --> C1[stop queueing, drop queued entries]
  C --> C2[leaf STAYS in tree]
  C --> C3[tell admin: member undeliverable, offer re-add]
  B -->|revoked / re-keyed| D[external Remove in every group]
  C2 -.returns.-> E[admin / peer / own device CONFIRMS re-add]
  E --> F[commit Add + Welcome]
```

## D2. Why not just remove more carefully

Considered: keep the auto-remove but make re-add robust (proactive, all group kinds).
Rejected — it keeps the silent membership-control surface the owner vetoed, and it
keeps destruction eager. Removing the trigger is simpler and strictly safer: a valid
member never leaves a group because their phone was off.

## D3. Manual re-add — who confirms

- Lobby / named group: an **admin** device, on an explicit prompt naming the user and
  device. No own-device-adds-own shortcut (an admin owns lobby/named membership).
- DM: the **peer's** device, on an explicit prompt (a DM has no admin; either member
  owns the DM's membership, per the `dms` commit-authority invariant).
- The server still relays `Keys.RequestReadd` so a stuck device can *ask*, and still
  sends the rejoin notice — but the notice is advisory: it populates a re-add prompt,
  it is never acted on without a tap. The server commits nothing itself.

## D4. Open — forward secrecy of a lingering inactive leaf (owner)

A leaf that stays in the tree while its device is gone means future epochs still
encrypt to a key that device's keystore holds. `max_past_epochs = 0` already bars it
from past epochs, but it can read *new* traffic if the device returns or is stolen.
Options: (a) accept it — the device is a legitimate member who was merely offline;
(b) a policy that excludes long-undeliverable leaves from new-epoch key material
without removing them (complex, non-standard). Drafted: (a). Owner call before apply.

## D5. Tree hygiene without auto-remove

Genuinely-gone-but-not-revoked devices are surfaced to the admin by the reconciler
(change `roster-of-record`) as drift between intent and tree, for a manual remove.
No automatic threshold removes a member. This keeps the tree tidy over time without a
hair-trigger that collapses small groups.
