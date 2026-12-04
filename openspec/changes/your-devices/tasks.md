## 1. Screen

- [ ] 1.1 Add `lib/devices/your_devices_screen.dart`: load the caller's own
  devices from `core.members()` filtered to `core.user.value`, mark the one
  whose hex equals `core.deviceId()` as "This device", and show a short hex id
  for each (arcade look, matching the other device/profile screens).
- [ ] 1.2 Give every device except the one in use a Revoke action that opens a
  confirmation dialog, calls `core.revokeDevice(hex)`, reloads the list, and
  surfaces a failure with a snack bar via `errorText()`.

## 2. Wiring

- [ ] 2.1 Add `Routes.yourDevices` and its table entry in `lib/app/routes.dart`.
- [ ] 2.2 Add a "Your devices" `ListTile` (key `settings-your-devices`) in the
  Profile tab's Settings section in `lib/profile/profile_screen.dart`, next to
  "Link a new device".

## 3. Tests

- [ ] 3.1 Record the revoked hex in the fake core (`test/support/fake_core_service.dart`).
- [ ] 3.2 Widget test in `app/test/` on the fake core, tagged
  `// spec: app-ui/your-devices`: own devices listed; the current device marked
  and not revocable; Revoke calls `core.revokeDevice` with the right hex and
  refreshes.
- [ ] 3.3 `cd app && flutter analyze` clean and `cd app && flutter test` green.
