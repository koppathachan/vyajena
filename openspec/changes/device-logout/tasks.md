## 1. Server — self-revoke authority

- [ ] 1.1 In the server's `Devices.RevokeDevice` handler, allow the caller to
  target its own device id (self-revoke) and keep rejecting a target that
  belongs to a different user. No `.proto` change (the RPC already exists).
- [ ] 1.2 Test `device-identity/device-revocation`: self-revoke closes the
  caller's stream and fails its next auth with `PERMISSION_DENIED`; a cross-user
  target is rejected and revokes nothing. (`// spec: device-identity/device-revocation`)

## 2. Core — logout()

- [ ] 2.1 Add `logout()` to `client::Client`: when connected, best-effort
  self-revoke via `Devices.RevokeDevice` for its own device id; then, regardless
  of outcome or connection, clear this device's keys from the OS key store and
  delete the sealed OpenMLS/SQLite store, reusing the `account-deletion` local
  wipe, and surface first-run / onboarding. Self-revoke failure must not block
  the wipe; `logout()` must not call `Devices.DeleteAccount`.
- [ ] 2.2 Test `client-runtime/logout-clears-local-state-and-returns-to-first-run`
  end-to-end against the real test server: logout while connected self-revokes
  then wipes; logout while offline still wipes; the account and sibling devices
  are untouched; self-revoke failure still wipes.
  (`// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run`)

## 3. Bridge — expose logout

- [ ] 3.1 Add `logout` to `bridge/src/api/` over `client::Client::logout` (no
  logic), then regenerate bindings: `cd app && flutter_rust_bridge_codegen
  generate`; commit `bridge/src/frb_generated.rs` and `app/lib/src/rust/`.
- [ ] 3.2 Add `logout` to `CoreService` (the one door to the bridge) in
  `app/lib/core/core_service.dart` and its fake in `app/test/support/`.
- [ ] 3.3 Test the bridge `logout` against the real test server in
  `bridge/tests/`. (`// spec: client-runtime/logout-clears-local-state-and-returns-to-first-run`)

## 4. App — removed screen and Profile logout

- [ ] 4.1 On the core's `Removed` event, replace the chat with a "this device was
  removed — set up again" screen (history stays readable; no wipe yet); its
  **Set up again** action calls `CoreService.logout()` and routes to onboarding.
- [ ] 4.2 Add a **Log out** action to the Profile tab's Account section calling
  `CoreService.logout()`, with client-side gating: linked device → confirm then
  logout; admin's identity-key device → block and point to `server admin-reset`
  (`admin-recovery`); non-admin identity-key device → blocking warning (loses
  identity, needs a fresh invite) then logout. Determine "holds the identity
  key" and admin-ness from existing core/`Devices.GetSelf` state.
- [ ] 4.3 Widget test `app-ui/this-device-was-removed-set-up-again` on the fake
  core: a `Removed` event shows the screen; Set up again calls `logout()` and
  lands on onboarding. (`// spec: app-ui/this-device-was-removed-set-up-again`)
- [ ] 4.4 Widget test `app-ui/log-out-this-device` on the fake core: linked
  device confirms and logs out; admin identity device is blocked with the
  recovery notice; member identity device warns then logs out.
  (`// spec: app-ui/log-out-this-device`)

## 5. Verify

- [ ] 5.1 `openspec validate device-logout --strict`, `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`,
  and `cd app && flutter analyze && flutter test` all pass; tick each task only
  when its tests pass.
