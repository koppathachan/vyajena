## Why

Today an invited member is **not verified**. `trust-verification` Part C
(design-only, deferred) makes a verified badge a separate, out-of-band gesture: a
member must **request** a badge and the admin **grants** it by signing an attestation
binding the member's user id to their key. The owner wants the opposite default —
**invited ⇒ verified-on-join** — so that being admitted through the admin's single-use,
username-bound invite is itself what makes the member verified, with no extra request.

The subtlety that shapes the whole design: the admin does **not** know the invitee's
identity key when it mints the invite — the invitee generates that key at signup
(`device-identity`: Signup with an invite). So the admin cannot attest at
invite-creation time. The attestation can only be minted when the admin's device
**observes** the key the invitee actually registered. The admin device already does
observe it, at a well-defined moment: when it adds the new user to the lobby it fetches
that user's KeyPackages and identity key and **pins** it (`key-directory`: KeyPackage
fetch, Clients verify the identity chain; `group-membership`: automatic add). This
change makes that pin the mint point.

This promotes `trust-verification` Part C into a build-ready change, per that change's
own banner ("promote parts to their own build-ready changes on owner approval"). Parts
A (recovery phrase) and B (quorum re-trust) stay in `trust-verification` as a design
record. See `design.md` for the shape options the owner has **not yet picked** and why
this change implements the Part-C-only fold.

## What Changes

- **New capability `invite-verified-identity`.** An **attestation** is an identity-key
  signature over `vyajena2-attestation-v1` binding a signer, a subject user id, the
  subject's identity public key, a kind (`VERIFIED_IDENTITY` / `REVOKED`) and an
  issued-at time. It is self-verifying: a client trusts it only by checking the
  signature against the signer's pinned identity key, never on the server's word.
- **Auto-mint on join.** When the admin device adds an invited user to the lobby (the
  automatic-add it already performs) and pins that user's identity key, it mints a
  `VERIFIED_IDENTITY` attestation over the key it pinned. Because the server is
  invite-only, every lobby member arrived through an admin invite, so "first add ⇒
  attestation" is exactly "invited ⇒ verified".
- **Self-verifying distribution.** The admin uploads the attestation with a new
  **admin-only** `Admin.PutAttestation`; the server stores the latest per user and
  serves it from a new **additive** `Keys.GetAttestations`. The server accepts a put
  only if it verifies against the admin's identity key and cannot forge one (no admin
  private key). A later-joining member fetches and re-verifies it — this is how badges
  reach members who join after the subject, without relying on message history
  (`max_past_epochs = 0`).
- **Badge display.** A client shows a user as verified only while it holds an unrevoked
  attestation that verifies against the admin's **currently pinned** key and whose
  subject key equals the user's **currently pinned** key. The **admin's own badge is
  intrinsic** (bootstrap/invite chain), with no attestation minted for it.
- **Re-key staleness + re-mint.** A changed subject key stales its attestation (the
  member drops to unverified via the existing `key-directory` re-trust path) until the
  admin re-adds and re-mints — which `reinvite-user` already triggers. A changed
  **admin** key (admin-recovery, or the review takeover of `review-admin-invite`)
  stales **every** member badge, and the admin device re-mints under the new admin key.
- **Admin revocation.** The admin can un-verify a member without a key change by signing
  a later `REVOKED` attestation; latest issued-at wins.

### Out of scope

- **Recovery phrase at onboarding** (`trust-verification` Part A) — a separate shape the
  owner may layer on top; it concerns the invitee's key recoverability, not being
  verified. See `design.md` D8.
- **Quorum re-trust** (`trust-verification` Part B) and **`replace-user` Phase 2**
  co-signed succession — different governance; this change only defines the shared
  attestation shape they can reuse (`design.md` D7).
- **Out-of-band safety-number comparison.** The badge means invite-provenance, not a
  QR/fingerprint comparison; the existing `key-directory` verify flow still lets an
  admin compare out of band if they choose (`design.md` D3).

## Open decisions

**Owner to pick the shape (not decided here) — D0 in `design.md`:**
1. **This change** — invite = verified badge (fold Part C only). *Recommended:* it is
   the precise, build-ready delivery of "invited ⇒ verified-on-join" with the least new
   surface.
2. Recovery phrase at onboarding (fold Part A) — layer on top; separate change.
3. Both A + C into the invite.
4. Keep exploring first.

Resolved within shape 1:
- **Mint point = the admin's lobby-add pin**, not invite-creation (the key is unknown
  then) — D1.
- **Distribution = self-verifying server-cached attestations** fetched on demand, not
  broadcast lobby messages — D2.
- **New capability + additive RPCs**, leaving `trust-verification`, `device-identity`
  and `key-directory` requirements unedited and only referenced — D5.

## Proto files touched

- `proto/vyajena/v1/keys.proto`: new `Attestation` message and `GetAttestations` RPC
  (additive).
- `proto/vyajena/v1/admin.proto`: new `PutAttestation` RPC (admin-only).
- Field numbers are left TBD here and fixed at implementation; after the edit,
  regenerate with `cargo run -p pbgen` and commit the generated `pb.rs` files.
- `protocol/`: add `ATTESTATION_CONTEXT = b"vyajena2-attestation-v1"` beside
  `DEVICE_CERT_CONTEXT` (not a proto change).

## Capabilities

### New Capabilities

- `invite-verified-identity`: the attestation format, auto-mint on join, self-verifying
  storage/serving, badge display, re-key staleness and re-mint, and admin revocation.

### Modified Capabilities

None. The change is additive: new RPCs and a new capability. It **reuses** without
editing `device-identity` (Invites, Signup with an invite, Bootstrap admin),
`key-directory` (KeyPackage fetch, Clients verify the identity chain, Identity key
lookup) and `group-membership` (automatic add).

## Invariants

No cryptographic invariant changes. "The server is the authority for routing, ordering
and membership, never history" and "verify each leaf's device certificate against the
user's pinned identity key" are reinforced: a badge is an admin **identity-key**
signature that clients verify themselves, and the server only caches and serves
self-verifying records, never asserting trust. The new capability and the new RPCs need
owner approval before apply.
