# Design — invite-verified-identity

Makes the default **invited ⇒ verified-on-join** and adds a stronger, human-mediated
**shared-secret challenge** path. Promotes `trust-verification` Part C and a join-time
variant of Part B's in-band challenge into one build-ready change. Decisions cite
`trust-verification` D9/D10 where they build on them. Owner decisions: 2026-12-07.

## D1. Two onboarding paths, one trust artifact.

- **Existing invite (unchanged):** the single-use invite payload (relay address, TLS
  pin, code, user id; QR / paste) keeps working as today. A user admitted through it is
  **invite-verified** — the admin mints an `INVITE`-method attestation when it adds them.
- **Paper invite (new):** the same invite, rendered as typeable fields the admin can
  write on paper (D2), optionally carrying an agreed **question** (D3). A user who
  answers the question is **challenge-verified** — a stronger `CHALLENGE`-method
  attestation.

Both paths end in the **same** attestation (D4), so there is one trust artifact with a
`method` tag, not two mechanisms. Keeping the existing invite untouched also keeps the
change additive and the self-hostable guard intact (D8).

```mermaid
flowchart TD
    C[Admin.CreateInvite username, optional question] --> R{How delivered?}
    R -->|QR / paste payload| P1[ordinary invite]
    R -->|typeable paper: addr + user id + code + pin fingerprint| P2[paper invite]
    P1 --> J[friend registers, admin adds to lobby, pins key]
    P2 --> Q{question set?}
    Q -->|no| J
    Q -->|yes| A[friend types answer, device binds it to its key, admin verifies proof]
    J --> MI[mint VERIFIED_IDENTITY / INVITE]
    A --> MC[mint VERIFIED_IDENTITY / CHALLENGE]
    MI --> D[Admin.PutAttestation -> served by Keys.GetAttestations]
    MC --> D
```

## D2. The paper invite keeps pinned TLS via a typeable fingerprint, not TOFU.

A friend can type a domain, a user id and a short code, but **not** the 44-character TLS
SPKI pin. `self-hostable` resolved the trust model to **invite-borne pin, TOFU rejected**
— so dropping the pin on the paper path would break a settled invariant. Instead the
paper carries a **short, typeable fingerprint** of the pin (a truncation/encoding of the
SPKI hash, Signal-safety-number style). The app connects, computes the fingerprint of
the certificate it is offered, and registers only if it matches — same guarantee as the
full pin, no first-use gap. The full QR/paste invite still carries the complete pin; the
fingerprint is the paper-only rendering of it.

**OQ1:** the fingerprint length — enough bits to resist a second-preimage/substitution
(≥ ~64 bits) while staying writable (≈ 10–12 base32 chars or a short word list). Settle
at implementation.

## D3. The challenge answer is bound to the key client-side; the server never reads it.

The owner wants a question "the answer to which only they know", agreed out of band
(phone). The security value is only real if the answer **binds the key** and the
**server cannot substitute**:

- The admin attaches the question to the invite (additive optional field on
  `Admin.CreateInvite`); the admin device keeps the agreed answer locally.
- The joining device derives `k = Argon2id(answer, salt)` and produces a **proof over its
  own identity public key** (e.g. `HMAC(k, identity_pubkey)` or a signature by a key
  derived from `k`). It uploads the proof, not the answer.
- The admin device, when it adds the joiner, fetches the identity key + proof, recomputes
  with the answer it holds, and mints a `CHALLENGE` attestation **only if the proof
  verifies**. A wrong answer → no challenge badge (the admin can alert / revoke).
- The **server only ever holds the proof**, which is bound to one specific key; it cannot
  read the answer and cannot substitute a key (it would have to forge a proof, which
  needs the answer). The proof is offline-guessable by whoever holds it, so Argon2id + a
  long answer is the defense (D4).

This is a **join-time** instance of `trust-verification` Part B's in-band challenge
(member confirms a key by a shared secret), signed into the same attestation.

**OQ2:** Argon2id parameters, HMAC-vs-signature, and salt derivation (a salt derived from
user id + code lets the admin recompute without extra state; a random stored salt is
stronger but needs storage). Settle at implementation.

## D4. One attestation format, with a method tag.

```
Attestation {
  signer_user_id        // the admin for this change
  subject_user_id
  subject_identity_key  // the exact key attested
  kind                  // VERIFIED_IDENTITY | REVOKED
  method                // INVITE | CHALLENGE   (on a VERIFIED_IDENTITY)
  issued_at             // unix seconds; latest wins per (subject, key)
  signature             // signer identity key over ATTESTATION_CONTEXT || canonical body
}
```

`ATTESTATION_CONTEXT = b"vyajena2-attestation-v1"` lives in `protocol/` beside
`DEVICE_CERT_CONTEXT` (invariant: signing context strings defined once in `protocol/`).
The body is a canonical, length-prefixed, fixed-order encoding so signing/verifying is
deterministic across server and core. A `REVOKED` record with a later `issued_at` over
the same subject+key supersedes a `VERIFIED_IDENTITY` one. The format is the same shape
as a **device certificate** (an identity-key signature over a binding) — this is a
user-level cert.

## D5. Distribution = self-verifying server-cached attestations; display shows the method.

Carrying the badge to **other** members by lobby broadcast fails: `max_past_epochs = 0`
means a later joiner never sees a past broadcast. So the admin uploads once
(`Admin.PutAttestation`); the server stores the latest per user and serves it on demand
(`Keys.GetAttestations`); any member fetches and verifies the admin signature itself. The
server cannot forge it (no admin private key). This mirrors how **device certs** are
stored next to a device and verified by clients (`device-identity`), one level up at the
user. It fetches naturally beside `Keys.GetIdentityKeys` / `FetchKeyPackages`, where the
admin key is already pinned.

Display is two-tier: invite-verified (method `INVITE`) vs. shared-secret verified (method
`CHALLENGE`). The badge is labelled as invite-provenance / shared-secret, **not** an
out-of-band fingerprint comparison, which it is not (D3's secret is admin↔friend, not a
device-to-device safety number). **OQ3:** the exact wording.

## D6. Re-key staleness, re-mint, revocation.

A badge is bound to a **specific** subject key, so a key change stales it:

- **Member re-key** (`reinvite-user`, a member relinking): members pin the new key and
  mark the user unverified via the existing `key-directory` re-trust prompt; the old
  attestation's `subject_identity_key` no longer matches, so it confers no badge. The
  admin re-adds (which `reinvite-user` already does) and re-mints → verified again. A
  re-invited **challenge** user must answer again to regain the `CHALLENGE` tier.
- **Admin re-key** (admin-recovery, or the review takeover of `review-admin-invite`):
  **every** member attestation was signed under the old admin key, which members now mark
  unverified → all member badges stale at once; the admin device re-mints under the new
  admin key. The admin's own badge is intrinsic (`trust-verification` D9), so no
  self-attestation.
- **Revocation (OQ4):** the admin can un-verify a member without a key change by signing
  a later `REVOKED` attestation; latest `issued_at` wins. In v1 or deferred — owner's
  call.

This is why badge display checks against the **currently** pinned admin key and subject
key, not the keys at mint time.

## D7. Relationship to trust-verification B / replace-user Phase 2.

- `trust-verification` **Part B** re-key quorum is a **member**-signed vouch over the
  admin's re-keyed identity — the same `Attestation` with a member `signer_user_id`.
  Promoting it reuses D4's format + the `GetAttestations` plumbing, adding only the
  tally/consent UI. This change already uses the **challenge** half of B at join-time.
- `replace-user` **Phase 2** (multi-admin co-signed succession) is **several** signers
  over a successor's key — a set of attestations with distinct signers. Different
  governance, same machinery. D4 is designed so a co-sign is N attestations, not a new
  primitive — satisfying `trust-verification` D10 ("one attestation format, reused").

## D8. Self-hostable / white-label: additive, agnostic, no hosted link.

Checked against `self-hostable` and `white-label`:

- The invite remains the **self-contained trust-and-config root**; the build bakes in no
  operator server, and the paper fingerprint commits to the same pin (no TOFU regression
  — `self-hostable` D1).
- A single company-owned **tap-to-open link** would break white-label (each operator
  ships its own app on its own bundle id / domain). So QR / paste / paper are the
  guaranteed, infrastructure-free delivery; a tappable link is an **optional** operator
  add-on, never required and never in the generic build.
- Everything added is in the shared `proto/` + `protocol/`, so all white-label builds
  negotiate the same contract ("change the artifact, never the protocol").

## D9 (from trust-verification D9). Admin badge is intrinsic.

The admin's badge comes from the bootstrap/invite chain (`device-identity`: Bootstrap
admin, Invites); no attestation is minted for the admin, and every member attestation is
anchored to the admin's pinned key.

## Open questions

- **OQ1** pin-fingerprint length (D2).
- **OQ2** Argon2id params, proof primitive, salt derivation (D3).
- **OQ3** two-tier display wording (D5).
- **OQ4** admin revocation in v1 or deferred (D6).
