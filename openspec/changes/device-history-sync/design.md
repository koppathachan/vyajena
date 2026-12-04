## Context

History in vyajena2 is per-device and local: each device decrypts messages and
stores them in sealed SQLite (invariant: "OpenMLS group state is in SQLite only
sealed under a storage key from the key store"). The server holds ciphertext only,
and only until delivered; it is "never history". A device can decrypt only epochs
from the one it joined onward (`max_past_epochs = 0`). Two paths bring a device
into a group with no past:

- **Fresh link** (device-identity: linking; app `link-a-device`). The new device
  is Added by a commit and gets a Welcome at the current epoch. Nothing before it.
- **Re-add after inactivity** (group-membership: Automatic re-add). A device idle
  > `inactivity_timeout` (default 7 days) is Removed, then re-Added on reconnect;
  "messages from while it was inactive SHALL NOT be delivered to it."

The owner asked whether these devices should see the user's existing history.
They should — but the two invariants above forbid the obvious server replay, so
the design is a genuine choice with cost, not a mechanical fix.

## Goals / Non-Goals

**Goals:**
- Give the owner a clear, invariant-respecting menu and the decisions each needs.

**Non-Goals (for this proposal):**
- Picking the approach — that is the owner's call (see proposal Open decisions).
- Writing specs or tasks before the approach is chosen.

## Decisions

Framed as options D1–D3; the owner selects one (and the bounds in the Open
decisions) before this becomes a build-ready change.

**D1 — Status quo, made explicit (cheapest, preserves everything).** A new or
re-added device starts at "now". The app shows a one-line notice on such a device
("Messages from before this device joined aren't copied here") so the empty chat
is understood, not alarming — and ties into the "Your devices" screen, where an
idle-removed device also temporarily drops off the list. No protocol, server,
core or proto change; only an `app-ui` notice. This is the honest floor: if the
owner does not want the complexity of D2, we at least stop the silent empty-chat
surprise.

**D2 — Peer-to-peer E2EE history transfer (only invariant-preserving backfill).**
When a device of user U joins (fresh link or re-add) and another device of U is
online, that existing device encrypts a bounded window of history (last N days or
N messages, per the Open decisions) to the joining device's identity key and sends
it — as a new application-message kind delivered only to that device, or an
out-of-band encrypted bundle. The server routes ciphertext and never sees
plaintext, so "server never history" holds, and the transfer is keyed to the new
device directly, so `max_past_epochs = 0` is irrelevant (it is not MLS epoch
replay). Costs: a source device must be **online**; new wire surface
(**proto-first**); client work to select, bound, encrypt, send, receive and merge
history; and a decision on media (blobs may have expired server-side).

**D3 — Server-retained / replayed history (rejected).** Keep ciphertext longer and
replay past epochs to the new device. Rejected twice over: the device cannot
decrypt pre-join epochs (`max_past_epochs = 0`), and retaining plaintext-equivalent
history on the server violates "the server is never history". Listed so the owner
sees it was considered and why it is out.

```mermaid
flowchart TD
    J[Device joins: fresh link or re-add] --> Q{Backfill history?}
    Q -->|D1 no| N[Start at now + show notice]
    Q -->|D2 yes| S{Another device of the user online?}
    S -->|yes| T[Online device encrypts bounded window to joiner → server routes ciphertext]
    S -->|no| W[Start at now; backfill when one next connects]
    Q -->|D3| X[Rejected: violates max_past_epochs=0 and server-never-history]
```

## Risks / Trade-offs

- **D2 needs an online source device.** → Fall back to D1's behaviour until one
  connects; never block the join on it.
- **D2 window vs storage.** → A bound (N days / messages) keeps both the transfer
  and the new device's store sane; the owner sets it.
- **Media.** → Server media blobs expire; old media may be ungettable even when
  text transfers. The owner decides whether D2 carries media or text only.
- **Re-add expectations differ from a fresh link.** → A returning device was a
  member before; backfilling its gap may be more expected than for a brand-new
  device. Open decision 4 separates the two.

## Open Questions

- All five Open decisions in `proposal.md` are owner-owed. This change is not
  apply-ready and intentionally has no specs or tasks yet; they follow the owner's
  choice of approach and bounds.
