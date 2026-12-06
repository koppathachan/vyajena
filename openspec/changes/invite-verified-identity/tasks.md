# Tasks — invite-verified-identity

> Build-ready, pending owner approval of the shape (D0 / OQ1). Do tasks in order; tick
> a task only when its tests pass. Proto tasks come first.

## 1. Proto + protocol

- [ ] 1.1 Add `Attestation` message (signer_user_id, subject_user_id,
  subject_identity_key, kind enum `VERIFIED_IDENTITY`/`REVOKED`, issued_at, signature)
  to `proto/vyajena/v1/keys.proto`; assign field numbers.
- [ ] 1.2 Add `rpc GetAttestations(GetAttestationsRequest) returns
  (GetAttestationsResponse)` to the `Keys` service (request: list of user ids; response:
  user id → Attestation) in `proto/vyajena/v1/keys.proto`.
- [ ] 1.3 Add `rpc PutAttestation(PutAttestationRequest) returns
  (PutAttestationResponse)` to the `Admin` service in `proto/vyajena/v1/admin.proto`.
- [ ] 1.4 `buf lint` and `buf breaking --against '.git#branch=main'` clean (additive).
- [ ] 1.5 `cargo run -p pbgen`; commit the regenerated `server/src/pb.rs`,
  `server/tests/support/pb.rs`, `client/src/pb.rs`.
- [ ] 1.6 Add `ATTESTATION_CONTEXT = b"vyajena2-attestation-v1"` and the canonical
  attestation body encode/verify helpers to `protocol/` (beside `DEVICE_CERT_CONTEXT`);
  tests in `protocol/tests/` for sign/verify round-trip and tamper-rejection.
  `// spec: invite-verified-identity/attestation-format-and-signing`.

## 2. Spike (risky assumption)

- [ ] 2.1 `spikes/mint-on-add/`: confirm the admin device, on the automatic lobby-add,
  has the joiner's identity key pinned at the point it can sign (`key-directory`:
  KeyPackage fetch returns the identity key; `group-membership`: automatic add). Record
  the exact call site and ordering in `design.md`, then delete the spike.

## 3. Server

- [ ] 3.1 Storage: latest attestation per subject user (migration
  `server/src/store/migrations/`), superseded by `issued_at`.
- [ ] 3.2 `Admin.PutAttestation`: admin-device-only; reject non-admin with
  `PERMISSION_DENIED`; reject an attestation whose signature does not verify against the
  admin's pinned identity key or whose signer is not the admin.
  `// spec: invite-verified-identity/attestations-are-stored-and-served-self-verifying`.
- [ ] 3.3 `Keys.GetAttestations`: return the stored attestation for each listed user,
  omitting users with none.
- [ ] 3.4 Server tests `server/tests/invite_verified_identity.rs` naming the server
  requirements (non-admin put rejected; forged put rejected; get returns the record).

## 4. Client core

- [ ] 4.1 Mint on add: when the core's admin device adds a user to the lobby and pins
  that user's identity key (first sight, no unexpected conflict), build a
  `VERIFIED_IDENTITY` attestation over the pinned key and call `Admin.PutAttestation`.
  `// spec: invite-verified-identity/admin-mints-a-verified-attestation-when-an-invited-user-joins`.
- [ ] 4.2 Re-mint: on re-add of a re-keyed member (reinvite-user path), mint afresh over
  the new key.
- [ ] 4.3 Admin re-key handling: after the core's own admin identity key changes, re-mint
  attestations for current lobby members under the new admin key.
  `// spec: invite-verified-identity/a-changed-identity-key-stales-the-badge-until-re-mint`.
- [ ] 4.4 Verification + badge state: compute a user's verified state from a fetched
  attestation — valid signature against the admin's currently pinned key, subject key ==
  currently pinned key, unrevoked (latest `issued_at` not `REVOKED`); admin is intrinsic.
  `// spec: invite-verified-identity/clients-verify-a-badge-against-the-admins-pinned-key-and-the-pinned-subject-key`,
  `// spec: invite-verified-identity/admin-badge-is-intrinsic`.
- [ ] 4.5 Admin revocation: admin can sign a later `REVOKED` attestation; latest wins.
  `// spec: invite-verified-identity/admin-revokes-a-badge`.
- [ ] 4.6 Core end-to-end tests `client/tests/` against the real test server: invited
  user verified on join; later joiner fetches and verifies; re-key stales then re-mint
  restores; admin re-key stales all then re-mint; revocation un-verifies.

## 5. Bridge + app

- [ ] 5.1 Bridge: expose a user's verified state (and a stable reason: invite-verified vs
  unverified vs revoked) from `bridge/src/api/`; `flutter_rust_bridge_codegen generate`;
  commit generated `bridge/src/frb_generated.rs` + `app/lib/src/rust/`.
- [ ] 5.2 App: show a verified badge on a member's identity; label it invite-verified,
  not an out-of-band safety-number check (design D3). Admin shown verified intrinsically.
- [ ] 5.3 App widget tests in `app/test/` on the fake core naming the display behaviour.

## 6. Docs + validate

- [ ] 6.1 `docs/architecture-decisions.md`: note the attestation primitive and that a
  badge is invite-provenance, not an out-of-band comparison; link `trust-verification`
  B and `replace-user` Phase 2 as reuses of the same format.
- [ ] 6.2 `openspec validate invite-verified-identity --strict` passes.
- [ ] 6.3 `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`,
  `cd app && flutter analyze` clean.
