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
- DM: the **peer's** device **or the user's own other device**, on an explicit prompt
  (a DM has no admin; either member owns the DM's membership, per the `dms`
  commit-authority invariant). The no-own-device rule is lobby/named only — a user's
  own second device adds no attack surface (same identity), and requiring the
  cross-user peer to tap to heal your own device is bad UX.
- The server still relays `Keys.RequestReadd` so a stuck device can *ask*, and still
  sends the rejoin notice — but the notice is advisory: it populates a re-add prompt,
  it is never acted on without a tap. The server commits nothing itself.

## D7. Finishing the model — return, re-raise, re-invite

Implementing D1–D6 exposed three gaps the first cut left; all are resolved here, spec
first.

- **A returning undeliverable device is not stalled or wedged.** Inactivity keeps the
  leaf (D1), so the client must treat a `RemovedNotice` for inactivity as a durable
  "you were unreachable since X", not a removal: it stops stalling the DM and stops
  marking the lobby removed. The device simply resumes — it is still a member. (A
  *genuine* epoch-behind wedge, from a commit pruned while away, is still caught by the
  sync check, independent of inactivity.) The old `removed_inactive` / stalled-inactive
  paths are dead and removed.
- **A re-add ask survives a confirmer that was offline.** Manual re-add (D3) has a
  permanent-stuck failure mode: a device asks (`RequestReadd`) for a DM/named group
  while the peer or admin is offline, so the live rejoin notice reaches nobody, and the
  ask is never re-raised. The server now re-raises the prompt to a confirming device on
  its next connect, for any group member awaiting re-add, until the Add lands. The
  durable marker is the per-`(device, group)` pending server-Remove the ask already
  records, read back for non-revoked devices (a revoked device's pending Remove is its
  eviction, never a re-add) — no new table, so nothing blocks a rollback.
- **A deliberate re-invite completes the DM without a tap (provisional, owner).** A
  re-invite *is* the human authorization, so completing an approved invite is not the
  silent re-add the owner vetoed. New devices (no leaf yet) are completed automatically
  by the existing "DM members kept complete" `JoinNotice` path, on both the
  peer-online and peer-reconnect routes, so the two are symmetric. Manual confirmation
  is for plain *recovery* of a device that merely went offline or wedged, not for a
  fresh invite. Owner confirming; if a tap is wanted there too it is a targeted change
  to the peer-online path and one test.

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

## D6. Spec fix: `direct-messages/Inactivity across groups`

That requirement said the server, on marking a device inactive, "issue[s] an external
Remove for it in every group" and that the DM `RejoinNotice` recipients "re-add it
under the DM commit authority rule" — i.e. the cross-group auto-remove / auto-re-add
this change removes. It is wrong under the new model, so this change carries a
MODIFIED delta for it (specs/direct-messages/spec.md): inactivity deletes the queue
in every group but removes the device from none, and the per-group `RejoinNotice`
raises a prompt that only an explicit human action acts on. The behavioural rationale
is the same small-group collapse recorded in D1.

## D8. How a client decides a server Remove is legitimate

The first cut of this change added a client gate: commit a server Remove only when the
removed leaf's certificate no longer verifies against the user's pinned identity key.
It was meant to enforce "a client refuses an inactivity Remove." It is wrong, and it is
dropped.

- **Cert-validity is not revocation.** Account deletion and admin revocation revoke a
  device without changing its identity key, so its leaf certificate still verifies —
  the gate blocked those legitimate Removes, and with the admin offline a plain member
  could not commit them, so OpenMLS then refused the member's own sends (a pending
  proposal it could not clear). A re-key is only detected after the committer has
  itself accepted the new key; before that the old leaf still verifies against the
  still-old pinned key, so the gate also blocked the re-invite DM flow that is supposed
  to heal with no one tapping. Both worked before the gate.
- **The real protection is server-side.** After this change the server issues an
  external Remove *only* for a revoked or re-keyed leaf and none for inactivity
  (Liveness never shrinks a group; Revoked devices leave every group). So every server
  Remove a client sees is already legitimate, and any member commits it — which is what
  `group-membership: Revoked devices leave every group` has always said ("any member
  device commits").
- **The one residual guard.** A client still refuses a server Remove of *its own*
  still-valid leaf: a device leaves only by its own leaf rotation or a deliberate
  leave, so this cannot block a legitimate flow, and it stops a server from tricking a
  device into evicting itself.
- **Residual risk and the proper fix (follow-up, not here).** A compromised server
  could still instruct honest clients to evict a *valid other* member by issuing a
  Remove for them. The cert gate did not actually stop this (it is bypassed for any
  cert-valid member). The sound client-side defense is an **admin-signed** revocation
  that the client verifies against a pinned admin key before committing a Remove — out
  of scope here, tracked for change `roster-of-record` / admin-recovery.

## Archive status (2026-12-16)

All code and test tasks are done (6.3/6.4 re-run green before archive). Archived with one owner-only task outstanding: 7.1, the post-deploy check on the real server (collapsed named groups stay intact, an offline member stays a member, the admin's re-add prompt restores a group only on tap). Any repair of an already-collapsed group remains separate, owner-approved remediation.
