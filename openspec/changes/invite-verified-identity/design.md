# Design — invite-verified-identity

Promotes `trust-verification` Part C ("verified badges = admin-signed attestations")
into a build-ready change that makes the default **invited ⇒ verified-on-join**.
Decisions cite `trust-verification` D9/D10 where they build on them.

## D0. The shape is the owner's call; this change is shape 1.

The owner has **not** picked a shape. Surfacing them:

| Shape | What it folds | What it delivers | Cost |
|---|---|---|---|
| **1 (this change)** | Part C | invited ⇒ verified badge, auto | one attestation primitive + 2 RPCs |
| 2 | Part A | invitee can recover their key later | 24-word phrase UX at onboarding; Argon2id; `RecoverDevice` RPC |
| 3 | A + C | both | shapes 1 + 2 together |
| 4 | — | keep exploring | — |

Shape 1 is recommended because it is the *literal* reading of "invited ⇒ verified":
Part C is the part that defines a verified badge. Part A (recovery phrase) is
orthogonal — it is about the invitee being able to **recover their own key**, not about
being **verified** — and it adds a 24-word-phrase step to every acceptance (D8). The two
are cleanly separable, so this change does only Part C and leaves A promotable on its
own. The decision is recorded as resolved only if the owner picks shape 1.

## D1. Mint point = the admin's lobby-add pin, not invite-creation.

The admin cannot attest at `Admin.CreateInvite` time: the invitee has not generated a
key yet (`device-identity`: Signup with an invite — the first device supplies the new
identity public key at `Devices.Register`). The admin device first **observes** the
registered key when it adds the new user to the lobby: the automatic-add path
(`group-membership`) has the admin fetch the joiner's KeyPackages, and
`Keys.FetchKeyPackages` returns "the device certificate **and the user's identity
public key**" (`key-directory`), which the admin device pins on first sight
(`key-directory`: Clients verify the identity chain). That pin is the binding event:
the admin is adding a user it itself invited (single-use, username-bound), so the key
it pins for that user id is exactly what the badge should attest.

Because the server is invite-only, **every** lobby member arrived through an admin
invite, so "mint on first add" is exactly "invited ⇒ verified" with no special-casing.
Re-invited users (`reinvite-user`) re-join through the same add path, so they are
re-minted automatically.

The admin device SHALL NOT mint over a key the `key-directory` check flags as an
**unexpected** conflict (a pinned key changing when the admin did not initiate a
re-invite): that is the safety-number-changed case, which must be acknowledged, not
silently attested.

```mermaid
sequenceDiagram
    participant A as Admin device
    participant S as Server
    participant I as Invitee (fresh install)
    participant M as Other member
    A->>S: Admin.CreateInvite(alice@chat)  %% key unknown here
    A-->>I: invite payload (out of band)
    I->>S: Devices.Register(invite, new identity key, cert)
    I->>S: Keys.UploadKeyPackages
    Note over S,A: Alice's JoinNotice -> automatic add
    A->>S: Keys.FetchKeyPackages(alice@chat)
    S-->>A: KeyPackage + cert + Alice's identity key
    Note over A: pin Alice's key (first sight)
    A->>A: mint VERIFIED_IDENTITY attestation over pinned key
    A->>S: Admin.PutAttestation(signed attestation)
    A->>S: commit Add(Alice) + Welcome
    M->>S: Keys.GetAttestations(alice@chat)
    S-->>M: admin-signed attestation
    Note over M: verify vs admin's pinned key -> Alice verified
```

## D2. Distribution = self-verifying server-cached attestations, not lobby broadcast.

Two ways to carry the badge to **other** members:

- **(a) broadcast** the attestation as an encrypted lobby message (like profiles /
  group settings travel in-band). Problem: `max_past_epochs = 0` and new joiners get no
  history, so a member who joins *after* the subject never sees the past broadcast; the
  admin would have to re-broadcast on every join.
- **(b) server-cached, self-verifying** (chosen): the admin uploads the attestation
  once (`Admin.PutAttestation`); the server stores the latest per user and serves it on
  demand (`Keys.GetAttestations`). Anyone can fetch it at any time and verify the admin
  signature themselves. The server cannot forge it (no admin private key) and cannot
  suppress-without-detection any more than it already can for identity keys.

(b) mirrors how **device certificates** already work — identity-key-signed records the
server stores next to a device and clients verify (`device-identity`: User identity key
and device certificates). The attestation is the same shape one level up: an
identity-key-signed record stored next to a **user**. It fetches naturally alongside
`Keys.GetIdentityKeys` / `Keys.FetchKeyPackages`, so the client already has the admin
key pinned when it verifies.

## D3. What the badge MEANS (honesty).

The badge asserts: *"this user id registered this identity key under a single-use
invite I, the admin, minted for that user id, against my server."* It is a
**provenance** attestation, **not** an out-of-band safety-number/QR comparison with the
human. In this product's threat model that is appropriate: the admin owns the single
self-hosted server and hands the invite to the person out of band; the only actor that
could substitute a key is the admin's own server, which the admin already trusts. This
is **the same guarantee Part C already gives** — Part C's admin also learns the key
from the key directory; folding into the invite removes the manual request/grant
gesture, it does not weaken the cryptography. The one thing auto-mint gives up is the
*option* of a human-in-the-loop comparison before granting; the existing `key-directory`
verify flow still lets an admin compare out of band and the badge does not claim they
did. Clients MUST label the badge as invite-verified, not as a fingerprint check.

## D4. Attestation format.

One format, reused by Parts B and Phase 2 later (D7, and `trust-verification` D10):

```
Attestation {
  signer_user_id        // who signs (the admin for this change)
  subject_user_id       // who it is about
  subject_identity_key  // the exact key being attested (bytes)
  kind                  // VERIFIED_IDENTITY | REVOKED
  issued_at             // unix seconds; latest wins per (subject, key)
  signature             // signer identity key over ATTESTATION_CONTEXT || canonical body
}
```

`ATTESTATION_CONTEXT = b"vyajena2-attestation-v1"` lives in `protocol/` beside
`DEVICE_CERT_CONTEXT`, per the invariant that signing context strings are defined once
in `protocol/`. The body is a canonical encoding of the fields above (fixed field order,
length-prefixed), so signing and verifying are deterministic across server and core.
Verification: check `signature` against the signer's **pinned** identity key; for a
badge the signer MUST be the admin. A `REVOKED` record with a later `issued_at` over the
same subject+key supersedes a `VERIFIED_IDENTITY` one.

## D5. New capability + additive RPCs; touch no existing requirement.

The change adds a capability and two additive RPCs (`Keys.GetAttestations`,
`Admin.PutAttestation`). It deliberately edits **no** existing requirement:
`device-identity`, `key-directory` and `group-membership` already provide invite
provenance, key pinning and the add path; this change references them. Keeping it
additive keeps `buf breaking` clean and keeps `trust-verification` intact as the design
record for Parts A/B. (If the owner later prefers the attestation to ride *inside* the
`Keys.GetIdentityKeys` response instead of a separate RPC, that becomes a `key-directory`
modification — recorded here as the alternative, not chosen, to avoid changing a
hot-path response shape.)

## D6. Re-key staleness and re-mint.

A badge is bound to a **specific** subject key, so a key change automatically stales it:

- **Member re-key** (`reinvite-user`, admin-recovery of a member, a member relinking a
  lost identity): members pin the new key and mark the user unverified via the existing
  `key-directory` re-trust prompt. The old attestation's `subject_identity_key` no
  longer equals the pinned key, so it confers no badge. The admin re-adds the user
  (which `reinvite-user` already does) and re-mints over the new key → verified again.
- **Admin re-key** (admin-recovery, or the review takeover in `review-admin-invite`,
  which re-keys the admin to the reviewer's device): **every** member attestation was
  signed under the *old* admin key, which members now mark unverified. So all member
  badges go stale at once. The admin device re-mints attestations for current members
  under the new admin key. (The admin's **own** badge is intrinsic — D9 of
  `trust-verification` — so it needs no self-attestation.)

This is why the badge-display requirement checks the attestation against the admin's
**currently** pinned key and the subject's **currently** pinned key, not the keys at
mint time.

## D7. Relationship to replace-user Phase 2 and trust-verification B.

- `trust-verification` **Part B** (quorum re-trust) is a **member**-signed vouch over
  the admin's re-keyed identity — the same `Attestation` shape with `signer_user_id` a
  member and `subject_user_id` the admin. Promoting B should reuse D4's format and the
  `Keys.GetAttestations` plumbing, adding only the tally/consent UI.
- `replace-user` **Phase 2** (multi-admin co-signed succession) is **several** signers
  over a successor's key — a set of `Attestation`s with distinct `signer_user_id`s.
  Different governance (multi-admin), same signing machinery. This change's format is
  designed not to duplicate it: a co-sign is N attestations, not a new primitive.

So this change deliberately defines THE attestation primitive once (D4), satisfying
`trust-verification` D10 ("define one attestation format and reuse it across all
three").

## D8. Why Part A (recovery phrase) is NOT folded here.

Folding A would prompt the new member to set a 24-word recovery phrase during invite
acceptance (`trust-verification` D1/D2). That is valuable but is a different axis: it
makes the invitee's **own** key recoverable, it does not make them **verified**. It also
adds real onboarding friction (phrase choice + strength check) to every join, needs
Argon2id parameter and lockout decisions (`trust-verification` OQs), and a new
`RecoverDevice` RPC. None of that is needed for "invited ⇒ verified". Kept as the
owner's shape-2/3 option, promotable as its own change citing `trust-verification` Part
A.

## Open questions (for the owner / at apply)

- **OQ1 — shape:** D0. Does the owner want shape 1 (this), or A folded too (3)?
- **OQ2 — separate RPC vs. folding into `GetIdentityKeys`:** D5. Separate is chosen;
  confirm we do not want the attestation on the identity-key hot path.
- **OQ3 — admin re-mint trigger:** D6. Re-mint on the admin's next connect after its own
  key change, or lazily when a member reports an admin-stale badge? (Both end at the
  same state; affects only latency.)
- **OQ4 — revocation surface:** is admin revocation (D4 `REVOKED`) in v1, or deferred
  until there is a UI reason to un-verify without a key change?
