## Why

Revoking a device removes it on the **server** — `Devices.RevokeDevice` bars its
auth and closes its stream (device-identity: Device revocation), and the new "Your
devices" screen (change `your-devices`, PR #103) finally gives a user a button to
revoke a lost phone. But revocation does **nothing to the revoked device's own
local data.** Its plaintext history lives in sealed local SQLite, and today the
core explicitly keeps it: on `PERMISSION_DENIED` the core emits `Removed` and
"Bob's history stays readable" (client-runtime: Connection lifecycle), and the
device-reset wipe "SHALL run only on an explicit caller request, never
automatically, even after `Removed`" (client-runtime: Device reset, change
`replace-user`).

So the lost-phone story is only half-done: you revoke the phone from your tablet,
the server bars it — and the phone still holds every decrypted message. Whoever
has the phone, if they can unlock the app, reads the history. The revoke gives a
false sense of safety (owner, 2026-12-05).

The server cannot reach in and wipe the device: that would need a plaintext channel
or server-held history, both forbidden by the invariants (the relay and server see
ciphertext only; the server is never history). The one invariant-respecting
mechanism is a **self-wipe**: the revoked device, when it next connects and learns
from the server that it was revoked, erases its own local state with the existing
device reset.

## What Changes

- **A revoked device erases itself when it learns it was revoked.** When the core
  completes the authenticated challenge and the server answers `PERMISSION_DENIED`
  with a revocation reason of *self-revoke* (the user revoked this device from
  another of their own devices) or *account-deletion*, the core invokes the
  existing device reset (client-runtime: Device reset) **without user action** —
  erasing the local account, every group and DM, message history, pending jobs and
  the device's key-store keys — then returns the app to first-run. This is the one
  case where the reset runs automatically; it refines the "never automatically"
  caveat for a revocation the user themselves initiated.
- **An admin removal does not wipe (unchanged).** When the reason is *admin
  removal* (`Admin.RemoveUser` / group-membership: Removing a user), the core keeps
  today's behaviour: it emits `Removed` and history stays readable. The product
  does not let one user remotely destroy another's local copy; that stays a
  deliberate non-wipe.
- **The server tells the authenticated-but-revoked device *why*.** Proto-first: the
  auth rejection carries a `RevocationReason`, returned **only after the device's
  signature verifies** — so a prober without the device's auth key still learns
  nothing (wire-transport: Session authentication keeps that privacy property).
- **The revoke confirmation says so.** The "Your devices" Revoke dialog warns that
  the revoked device will erase its local history the next time it connects, and
  that a device kept offline is only wiped once it comes online.

## Capabilities

### New Capabilities

<!-- none -->

### Modified Capabilities

- `wire-transport`: the authenticated rejection of a revoked device carries a
  revocation reason, disclosed only after the signature verifies.
- `client-runtime`: the core wipes itself automatically (via device reset) on a
  self-revoke or account-deletion reason; an admin-removal reason keeps history
  readable as before.
- `app-ui`: the "Your devices" Revoke confirmation warns that the device erases its
  local history on its next connect.

## Open decision

- **Does an admin removal also wipe?** This change wipes only on a revocation the
  user initiated (self-revoke, account-deletion) and keeps the current "history
  stays readable" for `Admin.RemoveUser`, to avoid turning admin removal into a
  remote wipe of someone else's device. **Recommendation: keep it as drafted** (no
  wipe on admin removal). If the owner instead wants *any* revocation to wipe, drop
  the reason entirely and wipe on every `PERMISSION_DENIED` → `Removed` — that needs
  **no** proto/server change (client-only), but it reverses the deliberate
  admin-removal stance and lets an admin erase an ejected member's phone. See
  design D1.

## Proto files touched

- A `RevocationReason` enum (self-revoke, account-deletion, admin-removal) carried
  on the `Devices.Authenticate` rejection path in `proto/vyajena/v1/` (proto-first),
  plus a `protocol/` table mapping each reason to whether it triggers a self-wipe.

## Impact

- `proto/` (the reason + regenerated `pb.rs`), `protocol/` (reason → wipe policy),
  `server/` (set the reason when rejecting a revoked device's authenticated
  challenge; it already knows which RPC revoked it), `client/` (on the reason,
  invoke device reset for self-revoke/account-deletion, else keep history), `app/`
  (revoke-confirmation wording; the post-wipe first-run reuses the existing
  `Removed`/reset path). The wipe is best-effort by nature: a revoked device that
  never reconnects is never wiped — stated as a non-goal.
