## Context

A device's history is plaintext in sealed local SQLite; the server holds ciphertext
only and is never history. Revocation today is server-side only:

- `Devices.RevokeDevice` bars a device's auth and closes its stream
  (device-identity: Device revocation). The "Your devices" screen (change
  `your-devices`) calls it to remove a lost phone.
- `Admin.RemoveUser` revokes every device of a user (group-membership: Removing a
  user); `Devices.DeleteAccount` revokes every device of the deleting account
  (account-deletion).

All three make the revoked device fail `Devices.Authenticate` with
`PERMISSION_DENIED`, which the core surfaces as `Removed` (client-runtime:
Connection lifecycle). None of them touches the device's local plaintext: the core
keeps history readable and never resets on its own (client-runtime: Device reset,
`replace-user`: "never automatically, even after `Removed`"). The owner wants a
revoked device — above all a lost phone the user deliberately revoked — to erase
its own history (owner, 2026-12-05).

A key fact makes this clean: **only a genuine revocation produces
`PERMISSION_DENIED` on `Devices.Authenticate`.** Removal from a group for inactivity
does *not* — an inactive device of a non-revoked user stays authenticated and is
auto-re-added (group-membership: Inactive devices / Automatic re-add). So the auth
rejection is an unambiguous "this device is revoked" signal; the only thing the core
cannot tell from it alone is *which kind* of revocation.

## Goals / Non-Goals

**Goals:**
- A device the user revoked (from "Your devices") or whose account was deleted
  erases its own local history and keys when it next learns it was revoked.
- Preserve the privacy property that a prober without the device's auth key cannot
  learn whether the device is revoked.
- Preserve today's "history stays readable" for an admin removal.

**Non-Goals:**
- Reaching an **offline** device. The wipe fires only when the revoked device
  reconnects and completes the authenticated challenge; a phone kept off, in
  airplane mode, or with the app never launched is never wiped. There is no
  invariant-respecting way around this (no plaintext channel, no server history).
  Device-at-rest protection for that window is the key store's job, out of scope.
- Wiping *other members'* copies of the conversation (that is account-deletion's
  documented non-goal).
- Changing what revocation means on the server (it already bars auth + stream).

## Decisions

**D1 — Reason-gated self-wipe (CHOSEN).** The server already knows *why* a device is
revoked (which RPC did it, and whether the caller was the same user). It attaches a
`RevocationReason` to the authenticated rejection; the core wipes only for
`SELF_REVOKE` and `ACCOUNT_DELETED`, and keeps history for `REMOVED_BY_ADMIN`.

Rationale: the owner's concern is the user's *own* device (lost phone) and their own
account deletion — cases where the user wants the data gone. Admin removal is
different: wiping there would let the sole admin remotely destroy an ejected
member's local history, reversing a deliberate stance (client-runtime: Connection
lifecycle keeps "history stays readable" for admin removal; account-deletion keeps
other members' copies). Gating on the reason does the right thing for the owner's
case *without* silently making that policy change.

**D1-alt — Wipe on any revocation, no reason (REJECTED, offered to owner).** The
core could wipe on *every* `PERMISSION_DENIED` → `Removed`. This needs **no**
proto/server change — client-only, shippable by an app update alone — and is
strictly simpler. It is rejected as the default only because it also wipes a device
that an admin removed, reversing the admin-removal stance. Recorded as the one open
decision in the proposal: if the owner prefers maximal wipe and accepts
admin-removal wiping too, this variant is the lighter build. The choice is one bit.

**D2 — Reason disclosed only after the signature verifies.** The reason rides the
same post-signature path as today's `PERMISSION_DENIED` (wire-transport: Session
authentication — the server answers a revoked device "only after its signature
checks out, so no one without the device's auth key learns whether it is revoked").
A wrong signature still gets a plain `UNAUTHENTICATED` with no reason, so the
disclosure leaks nothing to a prober; only the device holding its own auth key —
which is the device being wiped — learns its state.

**D3 — Reuse the existing device reset, don't invent a wipe.** The wipe is exactly
`reset()` (client-runtime: Device reset): erase the local account, every group and
DM, message history, pending jobs, and the identity/auth/MLS/storage keys from the
OS key store, then return to first-run. This change only makes the core *call* it
automatically for the two user-initiated reasons. It refines `replace-user`'s "never
automatically, even after `Removed`" for precisely those reasons; the two changes
reconcile that sentence at archive (the carve-out is: automatic only on a
user-initiated revocation reason).

**D4 — Server mapping.** `Devices.RevokeDevice` targeting another device of the
caller's own user → `SELF_REVOKE`. `Devices.DeleteAccount` → `ACCOUNT_DELETED`.
`Admin.RemoveUser` → `REMOVED_BY_ADMIN`. The mapping and the reason → wipe-policy
table live in `protocol/` so the server and core agree.

```mermaid
flowchart TD
    C[Revoked device reconnects] --> A[Signs challenge with its auth key]
    A --> V{Signature valid?}
    V -->|no| U[UNAUTHENTICATED, no reason - prober learns nothing]
    V -->|yes| P[PERMISSION_DENIED + RevocationReason]
    P --> K{Reason}
    K -->|SELF_REVOKE / ACCOUNT_DELETED| W[Core runs reset: erase history + keys -> first-run]
    K -->|REMOVED_BY_ADMIN| R[Core emits Removed; history stays readable]
```

## Risks / Trade-offs

- **Offline device never wiped.** → Inherent; stated as a non-goal. The revoke
  confirmation says the device is wiped only once it reconnects, so the user is not
  misled. Keystore-at-rest protection covers the offline window.
- **Irreversible auto-wipe.** → It fires only on an unambiguous server-confirmed
  revocation of *this* device for a user-initiated reason; it reuses `reset()`,
  which is already irreversible by design, and only after the server confirms (no
  wipe on a mere network error — that is not `PERMISSION_DENIED`).
- **A compromised/malicious server sending a false `SELF_REVOKE`.** → The server can
  already deny service and bar a device; the worst it gains here is making a device
  erase its own local copy. It cannot read anything (no plaintext leaves the
  device), and the device is already pinned to the server. Acceptable: the server is
  trusted for routing/membership, and the user chose it.
- **Reconciling with `replace-user`'s "never automatically".** → Narrow carve-out
  (user-initiated revocation reason only); noted for the archive step.

## Open Questions

- **Exact carrier of the reason** — a typed field on the `Authenticate` response vs.
  a `google.rpc.Status` detail on the `PERMISSION_DENIED`. Settled in the
  proto-first step; both keep the post-signature-only disclosure of D2.
