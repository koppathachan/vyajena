## Context

The core can be removed from its user's group in two ways: another of the
user's devices calls `Devices.RevokeDevice` (the admin lost-phone / "Your
devices" flow), or the server evicts it. On removal the server fails the
device's auth with `PERMISSION_DENIED` and closes its stream with
`PERMISSION_DENIED` (`device-identity: Device revocation`), and the core
already emits a terminal `Removed` event and stops reconnecting
(`client-runtime: Connection lifecycle`). But the app ignores `Removed` and still
treats that like any disconnect: it keeps the cached chat up with an offline
indicator and offers no way forward. There is also no voluntary logout.

Relevant existing behavior we build on, not duplicate:
- `account-deletion: The initiating device wipes itself on success` already
  defines a local wipe (keys out of the OS key store, sealed store cleared,
  return to first-run) after a confirmed `Devices.DeleteAccount`.
- `account-deletion: The admin cannot self-delete through the RPC` blocks
  in-app account deletion for the admin and routes resets to the operator
  (`admin-recovery`, `server admin-reset`).
- `device-identity`: the user identity key is generated on and held by the
  user's **first** device; linked devices carry only a device certificate
  signed by it. Only a device holding that identity key can approve new links.

Constraint: keys never leave the core; Dart only shows state. So detection,
self-revoke and the wipe all live in the core; the app reacts to an event.

## Goals / Non-Goals

**Goals:**
- A removed device shows a clear "this device was removed — set up again" state
  instead of a stale offline chat, with one action back to onboarding.
- A voluntary "log out / sign out this device" that clears local state and
  returns to onboarding, available on the admin's extra devices too.
- Never silently destroy an account's identity: guard logout of the
  identity-bearing device.

**Non-Goals:**
- No change to account deletion, revocation authority, or the "Your devices"
  revoke screen (`your-devices`).
- No new `.proto` message or RPC.
- No remote "log out device X" — a device only logs *itself* out (revoking
  another device is already `Devices.RevokeDevice`).

## Decisions

### D1 — `logout()` self-revokes when connected, else wipes locally
`logout()` runs: (1) if the stream is live, best-effort self-revoke via
`Devices.RevokeDevice` targeting the caller's own device id, so the group sheds
this leaf immediately and peers see a clean membership change; (2) regardless of
step 1's outcome, perform the `account-deletion` local wipe and return to
first-run. If offline (already removed, or no network), skip step 1 and wipe —
the device is or will be evicted by inactivity.

*Why over local-only wipe:* a local-only wipe leaves a live leaf in the group
until inactivity eviction, so peers keep encrypting to a device that is gone and
the sender's "Your devices" list still shows it. Self-revoke closes that window.
Cost: it requires the server to accept a `RevokeDevice` whose target is the
caller itself — a one-line authority check, no proto change (see `device-identity`
delta). Self-revoke is best-effort: its failure never blocks the local wipe.

### D2 — Guard logout of the identity-bearing device
The core knows whether it holds the user identity private key. Gating:

- **Linked (non-identity) device** — logout after a simple confirm. This is the
  common case (the admin's extra phone, a member's tablet) and the problem this
  change exists to fix.
- **Identity-bearing device, admin** — in-app logout is **blocked** and the app
  points to operator recovery (`server admin-reset`, `admin-recovery`), the same
  stance as the in-app delete block. Rationale: wiping it drops the admin's sole
  identity key; recovery is a deliberate host-side act, not a tap.
- **Identity-bearing device, non-admin** — logout is offered with a **blocking
  warning**: it loses the key that proves the user's identity and signs new
  device links, so rejoining needs a fresh invite (`reinvite-user`). Allowed
  because it is the user's own account and a legitimate "leave" path.

*Why:* mirrors the existing admin/member asymmetry in `account-deletion` and
avoids a one-tap identity-key loss, while still unblocking the admin's *extra*
devices, which is the whole point.

### D3 — The app reacts to the existing `Removed` event
Detection is already specified: on revocation the server answers `Authenticate`
and the stream with `PERMISSION_DENIED`, and the core emits `Removed` once and
stops reconnecting (`client-runtime: Connection lifecycle`). This change adds no
new detection; it adds the **app's** reaction: on `Removed` the app swaps the
chat for the set-up-again screen. The wipe is **not** automatic on `Removed` —
the user taps "Set up again" (which calls `logout()`) — so cached history is not
destroyed behind their back, and D2's identity-key warning is unnecessary here
because the device is already out of the group.

```mermaid
flowchart TD
  A[Core connected] -->|RevokeDevice by peer / evicted| B[Server: auth + stream<br/>PERMISSION_DENIED]
  B --> R[core emits Removed,<br/>stops reconnecting]
  R -->|existing behavior| C[App: 'This device was removed —<br/>set up again' screen]
  C -->|Set up again| L[core.logout\nlocal wipe only]
  L --> O[Onboarding / Join the group]

  P[Profile: Log out] -->|linked device| Q[confirm] --> L2[core.logout]
  P -->|identity device, admin| AR[Blocked → admin-recovery notice]
  P -->|identity device, non-admin| W[blocking warning] --> L2
  L2 -->|if connected: self-revoke| SR[Devices.RevokeDevice self]
  L2 --> O
```

## Risks / Trade-offs

- **Wiping the wrong device / data loss** → the wipe only runs on an explicit
  Profile action or the "Set up again" tap, never automatically on `removed`;
  the identity-device guard (D2) stands in front of the destructive case.
- **Self-revoke authority loosened** → the server change is narrow: a device may
  target *its own* id in `RevokeDevice` (it already may revoke a sibling device
  of the same user); no cross-user widening. Client and server both still check
  commit authority.
- **Misclassifying a transient error as removed** → not introduced here: the
  core already emits `Removed` only on `PERMISSION_DENIED` from `Authenticate`
  or the stream, and keeps ordinary network errors retryable
  (`client-runtime: Connection lifecycle`). The app trusts only the `Removed`
  event, so a flaky link never shows the set-up-again screen.
- **Stale cached chat before the user acts** → acceptable: the removed banner is
  shown over it and nothing new arrives; history is cleared only on wipe.

## Open Questions

- Non-admin identity device with *other* live devices: warn-and-allow (current
  D2) vs. steer them to revoke this device from another device instead. Leaning
  warn-and-allow for simplicity; revisit if it causes accidental lockouts.
- Whether "Set up again" should offer to keep the device registered and only
  re-link (no full wipe) when it was evicted but the identity is intact — out of
  scope for v1; v1 always wipes to onboarding.
