## Why

The core can already revoke a device end to end — `Devices.RevokeDevice` is a
real RPC, the server enforces it, and `client.revoke_device()` /
`bridge revoke_device()` expose it — and `device-identity: Device revocation`
specifies it with a "Lost phone" scenario. But the app has no screen that calls
it: `core.revokeDevice()` has zero callers in `app/lib`. A user can link a new
device from the Profile tab but cannot see their devices or remove a lost one
(owner report, 2026-12-04). This closes that gap with an app-only screen over the
existing RPC.

## What Changes

- **New "Your devices" screen** reached from the Profile tab's Settings section,
  next to "Link a new device". It lists the caller's own devices (from
  `core.members()`, filtered to `core.user.value`), each shown by a short hex id,
  and marks the device in use as "This device".
- **Revoke from the list.** Every device except the one in use offers a Revoke
  action; it confirms, calls `core.revokeDevice(hex)`, reloads the list, and
  surfaces a failure in a snack bar.
- **The device in use is never revocable.** It carries no Revoke action, so a
  user can never remove their last device from the app — structurally avoiding the
  single-device key-loss lockout.
- **No protocol, server or core change.** Dart UI only, over the existing bridge
  API; no `.proto`, `protocol/`, server or core edit, and no new bridge field.

## Capabilities

### New Capabilities

<!-- none -->

### Modified Capabilities

- `app-ui`: adds a "Your devices" screen requirement — view your own devices,
  mark the one in use, and revoke any other.

## Open decisions

- None new. The owner chose an app-only MVP (hex ids + a "This device" marker)
  and deferred device labels and last-active, which would need proto, server and
  core work (owner, 2026-12-04). This change implements only the MVP.

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change. Dart UI only, over the
  existing `Devices.RevokeDevice` RPC (already exposed as `core.revokeDevice`).

## Impact

- **App (`app/`):** new `lib/devices/your_devices_screen.dart`; `lib/app/routes.dart`
  (`Routes.yourDevices` + table entry); `lib/profile/profile_screen.dart` (a "Your
  devices" entry in Settings). New widget test in `test/`; `test/support/` fake
  records the revoked device.
- **No bridge/core/server change.**
