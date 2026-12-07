# Tasks — invite-verified-identity

> Build-ready, owner-approved shape (2026-12-07). Do tasks in order; tick a task only
> when its tests pass. Proto tasks first; the challenge-proof spike before code that
> relies on it.

## 1. Proto + protocol

- [x] 1.1 Add `Attestation` message (signer_user_id, subject_user_id,
  subject_identity_key, kind `VERIFIED_IDENTITY`/`REVOKED`, method `INVITE`/`CHALLENGE`,
  issued_at, signature) to `proto/vyajena/v1/keys.proto`.
- [x] 1.2 Add `rpc GetAttestations` to `Keys` (request: user ids; response: user id →
  Attestation) and the joiner's challenge-proof upload + question fetch (fields/RPC) to
  `proto/vyajena/v1/keys.proto`.
- [x] 1.3 Add `rpc PutAttestation` (admin-only) and an additive optional `question`
  field on `CreateInviteRequest` to `proto/vyajena/v1/admin.proto`.
- [x] 1.4 `buf lint` and `buf breaking --against '.git#branch=main'` clean (additive).
- [x] 1.5 `cargo run -p pbgen`; commit regenerated `server/src/pb.rs`,
  `server/tests/support/pb.rs`, `client/src/pb.rs`.
- [x] 1.6 `protocol/`: add `ATTESTATION_CONTEXT = b"vyajena2-attestation-v1"`, the
  canonical attestation body encode/verify, the Argon2id challenge-proof over an identity
  key (OQ2), and the TLS pin fingerprint encode/verify (OQ1), beside
  `DEVICE_CERT_CONTEXT`; tests in `protocol/tests/`.
  `// spec: invite-verified-identity/attestation-format-and-signing`.

## 2. Spikes (risky assumptions)

- [x] 2.1 `spikes/mint-on-add/`: confirm the admin device has the joiner's identity key
  pinned at the point it can sign, on the automatic lobby-add. Record the call site in
  `design.md`, delete the spike.
- [x] 2.2 `spikes/challenge-proof/`: confirm the Argon2id proof over the identity key
  round-trips (device produces, admin verifies with the agreed answer; server holds only
  the proof). Fix OQ2 params, record in `design.md`, delete the spike.

## 3. Server

- [x] 3.1 Storage: latest attestation per subject user (migration), superseded by
  `issued_at`; store the per-invite question and the uploaded challenge proof.
- [x] 3.2 `Admin.PutAttestation`: admin-device-only; reject non-admin with
  `PERMISSION_DENIED`; reject a record that does not verify against the admin's pinned
  identity key or whose signer is not the admin.
  `// spec: invite-verified-identity/attestations-are-stored-and-served-self-verifying`.
- [x] 3.3 `Keys.GetAttestations` returns the stored attestation per listed user; the
  question is fetchable by a joiner, the challenge proof uploadable — the server never
  stores the answer in readable form.
  `// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key`.
- [x] 3.4 `Admin.CreateInvite` accepts the optional `question` (additive; absent = an
  ordinary invite, unchanged).
- [x] 3.5 Server tests `server/tests/invite_verified_identity.rs` (non-admin put
  rejected; forged put rejected; get returns record; question round-trips; server never
  sees the answer).

## 4. Client core

- [ ] 4.1 Mint `INVITE`: on first lobby-add of an invited user (first-sight pin, no
  unexpected conflict), mint a `VERIFIED_IDENTITY`/`INVITE` attestation and
  `Admin.PutAttestation`.
  `// spec: invite-verified-identity/admin-mints-an-invite-method-attestation-when-an-invited-user-joins`.
- [ ] 4.2 Challenge join (joiner side): fetch the question, enforce answer length ≥ 24,
  case-sensitive, inner whitespace preserved, strength check; derive the Argon2id proof
  over the identity key; upload it.
  `// spec: invite-verified-identity/challenge-answer-strength-and-offline-guess-resistance`.
- [ ] 4.3 Challenge verify + mint `CHALLENGE` (admin side): verify the joiner's proof
  against the agreed answer; mint `VERIFIED_IDENTITY`/`CHALLENGE` only on success.
  `// spec: invite-verified-identity/challenge-invite-binds-a-shared-secret-answer-to-the-joiners-key`.
- [ ] 4.4 Paper invite entry + pin fingerprint: accept typeable address + user id + code
  + fingerprint; verify the server cert against the fingerprint; no TOFU fallback.
  `// spec: invite-verified-identity/paper-invite-is-typeable-and-preserves-pinned-tls`.
- [ ] 4.5 Badge state: verified only when the attestation verifies against the admin's
  currently pinned key and the subject's currently pinned key; expose the method;
  admin intrinsic.
  `// spec: invite-verified-identity/clients-verify-a-badge-against-the-admins-pinned-key-and-the-pinned-subject-key`,
  `// spec: invite-verified-identity/admin-badge-is-intrinsic`.
- [ ] 4.6 Re-key staleness + re-mint (member and admin re-key); admin revocation (later
  `REVOKED` wins).
  `// spec: invite-verified-identity/a-changed-identity-key-stales-the-badge-until-re-mint`,
  `// spec: invite-verified-identity/admin-revokes-a-badge`.
- [ ] 4.7 Core end-to-end tests `client/tests/` against the real test server: invite
  badge on join; paper-invite pinned connect; challenge pass → CHALLENGE badge; wrong
  answer → no CHALLENGE badge; later joiner fetches/verifies; re-key stales then re-mint;
  admin re-key stales all; revocation un-verifies.

## 5. Bridge + app

- [ ] 5.1 Bridge: expose verified state + method (invite / challenge / unverified /
  revoked), paper-invite entry, and the challenge answer prompt from `bridge/src/api/`;
  `flutter_rust_bridge_codegen generate`; commit generated `bridge/src/frb_generated.rs`
  + `app/lib/src/rust/`.
- [ ] 5.2 App — admin: optional question field when creating an invite; a "paper invite"
  rendering (address + user id + code + fingerprint) to share/print.
- [ ] 5.3 App — joiner: paper-invite entry screen; the agreed-question prompt; answer
  validation copy (≥ 24 chars, exact case).
- [ ] 5.4 App — display: verified badge with the two-tier method, labelled
  invite-provenance / shared-secret, not an out-of-band comparison (D5); admin intrinsic.
- [ ] 5.5 App widget tests in `app/test/` on the fake core naming the display + entry
  behaviour.

## 6. Docs + validate

- [ ] 6.1 `docs/architecture-decisions.md`: the attestation primitive, the two methods,
  the paper fingerprint (pinned TLS preserved, no TOFU), and the self-hostable /
  white-label stance (no hosted link baked in); link `trust-verification` B and
  `replace-user` Phase 2 as reuses of the same format.
- [ ] 6.2 `openspec validate invite-verified-identity --strict` passes.
- [ ] 6.3 `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check`,
  `cd app && flutter analyze` clean.
