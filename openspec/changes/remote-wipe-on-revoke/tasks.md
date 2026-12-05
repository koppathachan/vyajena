## 1. Proto-first — revocation reason on the auth rejection

- [ ] 1.1 Add a `RevocationReason` (`SELF_REVOKE`, `ACCOUNT_DELETED`,
  `REMOVED_BY_ADMIN`, plus an unspecified default) to `proto/vyajena/v1/` and carry
  it on the `Devices.Authenticate` rejection path (a typed field or a status
  detail). Update the wire-transport spec text.
- [ ] 1.2 `cargo run -p pbgen` and commit the regenerated `pb.rs` files. `buf lint`
  and `buf breaking --against '.git#branch=main'` clean.

## 2. Protocol — reason → wipe policy

- [ ] 2.1 In `protocol/`, add the mapping the server and core share: which
  `RevocationReason` each revoke path sets, and which reasons trigger a self-wipe
  (`SELF_REVOKE`, `ACCOUNT_DELETED`) vs. keep history (`REMOVED_BY_ADMIN`,
  unspecified). Tests in `protocol/tests/`.

## 3. Server — set the reason, only after the signature verifies

- [ ] 3.1 When the server rejects a revoked device's `Devices.Authenticate` *after*
  its signature verifies, include the `RevocationReason`: `SELF_REVOKE` when a
  device of the same user revoked it (`Devices.RevokeDevice`), `ACCOUNT_DELETED` for
  `Devices.DeleteAccount`, `REMOVED_BY_ADMIN` for `Admin.RemoveUser`. A wrong
  signature still returns a plain `UNAUTHENTICATED` with no reason.
- [ ] 3.2 Server tests tagged
  `// spec: wire-transport/a-revoked-device-learns-why`: each revoke path yields its
  reason to a valid-signature caller; a bad-signature caller gets `UNAUTHENTICATED`
  with no reason.

## 4. Core — auto-wipe on a user-initiated revocation

- [ ] 4.1 On an authenticated `PERMISSION_DENIED` carrying `SELF_REVOKE` or
  `ACCOUNT_DELETED`, the core invokes the existing device reset
  (client-runtime: Device reset) without user action, then emits `Removed`. On
  `REMOVED_BY_ADMIN` (or no reason) it emits `Removed` and leaves history readable,
  as today. Never wipe on a network error or `UNAUTHENTICATED`.
- [ ] 4.2 End-to-end tests in `client/tests/`, tagged
  `// spec: client-runtime/self-revoke-wipes-the-device` and
  `// spec: client-runtime/admin-removal-keeps-history`: a device revoked by the
  user's other device erases its account, chats, history and key-store keys and a
  fresh `register` then succeeds; an admin-removed device keeps readable history and
  does not reset.

## 5. App — revoke confirmation + post-wipe first-run

- [ ] 5.1 In the "Your devices" Revoke dialog (change `your-devices`), state that
  the revoked device will erase its local history the next time it connects, and
  that a device kept offline is wiped only once it comes online.
- [ ] 5.2 After the automatic wipe the app shows first-run / onboarding (reuse the
  existing `Removed`/reset path); no new screen.
- [ ] 5.3 Widget test tagged `// spec: app-ui/revoke-warns-device-erases-itself`:
  the Revoke confirmation shows the erase warning. `cd app && flutter analyze` +
  `cd app && flutter test` green.

## 6. Done

- [ ] 6.1 `openspec validate remote-wipe-on-revoke --strict`, `cargo test
  --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt
  --check`, `buf lint` all green.
