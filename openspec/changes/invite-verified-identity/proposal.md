## Why

Today an invited member is **not verified**. `trust-verification` Part C (design-only,
deferred) makes a verified badge a separate, out-of-band request + admin grant. The
owner wants **invited ⇒ verified-on-join**, and wants a second, stronger path: a
human-mediated **shared-secret challenge** so that being admitted proves the person is
really who the admin invited, not just whoever holds the invite.

The subtlety that shapes the design: the admin does **not** know the invitee's identity
key when it mints the invite — the invitee generates it at signup (`device-identity`:
Signup with an invite). So the admin cannot attest at invite-creation time. The admin
device already **observes and pins** that key when it adds the new user to the lobby
(`key-directory`: KeyPackage fetch, Clients verify the identity chain; `group-membership`:
automatic add). This change makes that pin the mint point, and adds an optional challenge
that is verified before the stronger badge is minted.

This promotes `trust-verification` Part C into a build-ready change (per that change's
own "promote a part on owner approval" banner) and folds in a join-time variant of Part
B's in-band challenge. Parts A (recovery phrase) and the re-key quorum of B stay in
`trust-verification` as a design record.

## What Changes

Two onboarding paths, both leaving the self-hostable model intact.

- **The existing invite is unchanged.** The ordinary single-use invite (relay address,
  TLS pin, code, user id; QR / paste) keeps working exactly as today. A user admitted
  through it becomes **invite-verified**: the admin device mints a `VERIFIED_IDENTITY`
  attestation with method `INVITE` over the key it pins when it adds them to the lobby.
  Since the server is invite-only, every member is at least invite-verified.
- **New: a paper invite.** An invite can be rendered as **typeable** fields — server
  address, user id and a short code — plus a short, typeable **fingerprint** of the TLS
  pin. The friend types them from a piece of paper; the app verifies the server's
  certificate against the fingerprint, so pinned TLS holds with **no** trust-on-first-use
  and **no** 44-character blob to type.
- **New: a shared-secret challenge.** The admin MAY attach an agreed question to an
  invite (an additive optional field on `Admin.CreateInvite`; the answer is agreed out of
  band, e.g. over the phone). The joining device binds the typed answer to its own
  identity key with an **Argon2id-derived proof**; the admin device verifies the proof
  against the agreed answer and only then mints a `VERIFIED_IDENTITY` attestation with
  method `CHALLENGE`. The **server never receives the answer** in readable form — it
  stores only the key-bound proof. The answer is **≥ 24 characters, case-sensitive**,
  inner whitespace preserved, with a strength check, because the proof is
  offline-guessable.
- **Attestation = the trust artifact.** An admin identity-key signature over
  `vyajena2-attestation-v1` binding {signer, subject, subject key, kind
  VERIFIED_IDENTITY/REVOKED, method INVITE/CHALLENGE, issued_at}. Self-verifying: a
  client trusts it only by checking the signature against the admin's pinned key, never
  on the server's word. Stored via admin-only `Admin.PutAttestation`, served by additive
  `Keys.GetAttestations`, so a later-joining member can fetch and re-verify it without
  message history (`max_past_epochs = 0`).
- **Badge display.** A client shows a user as verified only while it holds an unrevoked
  attestation that verifies against the admin's **currently pinned** key and whose
  subject key equals the user's **currently pinned** key, and shows the **method** so a
  challenge-verified user is distinguishable from an invite-verified one. The admin's own
  badge is **intrinsic** (bootstrap/invite chain).
- **Re-key staleness + re-mint** and **admin revocation** as before (a changed subject or
  admin key stales the badge; the admin re-mints; a later `REVOKED` attestation
  un-verifies without a key change).

### Self-hostable / white-label compatibility (checked)

- The **invite stays the self-contained trust-and-config root** (`self-hostable`: the
  invite names and proves the server). Nothing operator-specific is baked into the build;
  the paper fingerprint commits to the same pin, so there is no TOFU regression (that
  change explicitly rejected TOFU).
- **No hosted "tap-to-open" link is baked in.** A single company-owned link would break
  white-label (every operator ships their own app). QR / paste / paper are the
  guaranteed, infrastructure-free paths; a tappable link is left to an operator as an
  optional extra, not required and not in the generic build.
- The change is **additive** (a new capability, an optional `question` field, two new
  RPCs); it re-states no existing `self-hostable`, `white-label`, `device-identity` or
  `key-directory` requirement.

### Out of scope

- `trust-verification` Part A (recovery phrase) and the re-key **quorum** of Part B —
  promotable on their own; this change reuses the one attestation format they share
  (`design.md` D7).
- `replace-user` Phase 2 co-signed succession — different (multi-admin) governance, same
  signing machinery.

## Open decisions

Resolved with the owner (2026-12-07):
- Two paths: keep the existing invite **and** add a paper invite that opens an agreed
  question — D1.
- The challenge answer is **bound to the key client-side**; the server never reads it —
  D3. Answer floor **≥ 24 characters**, case-sensitive — D4.
- Paper invite preserves pinned TLS via a **typeable pin fingerprint**, not TOFU — D2.
- Delivery stays operator-agnostic; **no hosted link in the generic build** — D8.

Owner / implementer still to settle:
- **OQ1** pin-fingerprint length (bits vs. typeability; e.g. 10–12 chars) — D2.
- **OQ2** Argon2id parameters and the exact proof primitive (HMAC vs. signature over the
  key) and salt derivation — D3.
- **OQ3** two-tier display wording (invite-verified vs. shared-secret verified) — D5.
- **OQ4** is admin revocation in v1 or deferred — D6.

## Proto files touched

- `proto/vyajena/v1/keys.proto`: new `Attestation` message and `GetAttestations` RPC
  (additive); a way for the joiner to upload the challenge proof and fetch the question.
- `proto/vyajena/v1/admin.proto`: new `PutAttestation` RPC; an additive optional
  `question` field on `CreateInviteRequest`.
- Field numbers TBD; after the edit run `cargo run -p pbgen` and commit the generated
  `pb.rs`. `buf breaking` stays clean (additive).
- `protocol/`: add `ATTESTATION_CONTEXT = b"vyajena2-attestation-v1"` beside
  `DEVICE_CERT_CONTEXT`, and the challenge-proof / pin-fingerprint helpers.

## Capabilities

### New Capabilities

- `invite-verified-identity`: the attestation format; invite-method and challenge-method
  minting; the paper invite with a typeable pin fingerprint; self-verifying
  storage/serving; badge display; re-key staleness and re-mint; admin revocation.

### Modified Capabilities

None. The change is additive: a new capability, two new RPCs and one optional invite
field. It **reuses** without editing `device-identity` (Invites, Signup with an invite,
Bootstrap admin), `key-directory` (KeyPackage fetch, Clients verify the identity chain,
Identity key lookup), `group-membership` (automatic add), `self-hostable` and
`white-label`.

## Invariants

No cryptographic invariant changes. "The server is the authority ... never history" and
"verify each leaf's device certificate against the user's pinned identity key" are
reinforced: a badge is an admin identity-key signature clients verify themselves, the
challenge answer never reaches the server readable, and the server only caches and serves
self-verifying records. Pinned TLS is **preserved** on the paper path via the fingerprint
(no TOFU). The new capability, the new RPCs and the optional invite field need owner
approval before apply.
