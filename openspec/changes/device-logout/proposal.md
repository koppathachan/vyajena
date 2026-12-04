## Why

A device that has been removed from its user's group — revoked from another
device (`Devices.RevokeDevice`), or evicted — is stranded in the app: it keeps
showing its cached chat, the connection indicator reads offline, and there is no
in-app way out. There is also no voluntary "log out / sign out this device"
action at all. Worse for the admin: Profile → "Delete account" is disabled for
the admin (`account-deletion: The admin cannot self-delete through the RPC`), so
one of the admin's extra devices has literally no path back to onboarding to be
re-linked. Today the only recovery is to uninstall and reinstall the app
(owner report, device link/revoke E2E test, 2026-12-04). This change gives a
removed device a clear state and a way back, and adds a voluntary logout.

## What Changes

- **Core `logout()` API.** A new bridge/core call that clears this device's
  local state — its keys in the OS key store and its sealed OpenMLS/SQLite
  store — and returns the app to first-run / onboarding, reusing the local-wipe
  machinery that `account-deletion: The initiating device wipes itself` already
  defines. When the device is still connected, `logout()` first best-effort
  self-revokes so the group sheds its leaf immediately; when offline it wipes
  locally anyway. Logout does **not** delete the account on the server.
- **App reacts to the existing `Removed` event.** The core already detects
  removal and emits `Removed`, then stops reconnecting (`client-runtime:
  Connection lifecycle`; revocation fails auth and closes the stream with
  `PERMISSION_DENIED`, `device-identity: Device revocation`). Today the app
  leaves the stale offline chat up. This change makes the **app** act on
  `Removed`.
- **App "this device was removed — set up again" screen.** On `Removed` the app
  replaces the chat with a clear notice and a single **Set up again** action that
  runs the local wipe and lands on onboarding, where "I already have an account:
  link this device" works again.
- **Logout action in Profile.** A sign-out control in the Profile tab's Account
  section, available on any device (including the admin's) since it is local,
  not an account deletion.
- **Identity-key / last-device safety.** Logging out the device that holds the
  sole user identity key, or a user's only device, loses the account's identity
  and needs recovery. The app SHALL warn before wiping such a device; on the
  admin's identity-bearing device it directs to operator recovery
  (`server admin-reset`, `admin-recovery`), mirroring the in-app delete block.

No `.proto` change: `Devices.RevokeDevice` already exists and self-revoke, if
adopted, reuses it. No server behavior change is required beyond allowing a
device to target itself in `RevokeDevice` (confirmed or rejected in design.md).

## Capabilities

### New Capabilities
<!-- none -->

### Modified Capabilities

- `client-runtime`: adds a `logout()` that clears local state and returns to
  first-run. (The `Removed` event and stop-reconnecting already exist in
  `Connection lifecycle`; unchanged here.)
- `app-ui`: adds a Profile logout action, a "this device was removed — set up
  again" screen that replaces the chat on the `removed` state, and the
  identity-key / last-device logout warning.
- `device-identity`: clarifies that a device MAY revoke itself via
  `Devices.RevokeDevice` (the voluntary-logout self-revoke), if design.md adopts
  that over a local-only wipe.

## Impact

- Core (`client/`): new `logout` on `client::Client` (self-revoke when
  connected, then local wipe). The `Removed` event / stop-reconnecting already
  exist in the connection lifecycle.
- Bridge (`bridge/src/api/`): expose `logout`; regenerate Flutter bindings.
- App (`app/lib/`): removed-device screen, Profile logout action and warning,
  onboarding re-entry.
- Server (`server/`): only if self-revoke is adopted — allow `RevokeDevice` to
  target the caller's own device; no `.proto` change.

## Open decisions

- **D1 — Voluntary logout: self-revoke vs local-only wipe.** Whether `logout()`
  self-revokes server-side (clean, immediate group removal) or only wipes
  locally and relies on inactivity eviction. Resolved in design.md.
- **D2 — Identity-key device logout.** Exactly when to block vs warn: the
  admin's identity device (→ `admin-recovery`) vs any user's sole/identity
  device. Resolved in design.md.
