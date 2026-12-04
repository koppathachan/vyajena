## Why

Live messages already fan out to all of a user's devices (message-delivery:
Per-device queues — "one entry per active member device other than the sender",
including the sender's own other devices). But **past** messages do not: a newly
**linked** device joins at the current epoch via its Welcome and sees an empty
chat, and a device **re-added after inactivity** is told "messages from while it
was inactive SHALL NOT be delivered to it" (group-membership: Automatic re-add).
So a user's second phone, or a phone back from a drawer, shows none of the history
the first phone holds. This is a real multi-device gap (owner, 2026-12-04).

It collides head-on with two invariants, which is why it is a **decision-first**
proposal, not a build-ready one:

- **`max_past_epochs = 0`** — a device cannot decrypt any epoch before the one it
  joined, so the server cannot simply replay old ciphertext to it.
- **"The server is the authority for routing, ordering and membership, never
  history."** — history lives only in each device's sealed local SQLite; the
  server holds no plaintext and keeps only undelivered ciphertext.

Any backfill must respect both. This proposal lays out the options and the
decisions the owner must make before specs are written.

## What Changes

- **Build-ready floor (in this change):** a freshly linked device SHALL make clear
  that messages from before it was linked are not on it, rather than present a
  silently empty conversation. This holds under **every** approach below — it is
  also the fallback when no other device is online to supply history — so it is
  specified now. (A re-added-after-inactivity device already shows a "not kept"
  notice, per group-membership: Automatic re-add.) App-only; no crypto/server/proto
  change.
- **Open decision — backfill (deferred to the owner):** whether, and how, earlier
  history is actually copied to a new/returning device. One of:
  - **A (no backfill):** the floor notice is the whole behaviour; devices start
    from "now". No crypto/server/proto change.
  - **B (peer-to-peer E2EE backfill):** an existing online device of the same user
    encrypts a bounded window of recent history to the new device and sends it;
    the server never sees plaintext. New wire surface → **proto-first**.
  - **C (server-retained history):** listed only to be rejected — it violates both
    invariants above.

## Capabilities

### New Capabilities

<!-- The backfill transport (approach B) would add a `device-history-sync`
capability (peer-to-peer history transfer). Named after the owner picks B. -->

### Modified Capabilities

- `app-ui`: a freshly linked device shows it has no earlier history (the
  build-ready floor). The backfill itself, if chosen, would also touch
  `message-delivery`/`device-identity`, `client-runtime` and the proto — left out
  until the owner picks an approach.

## Open decisions

**For the owner — nothing is specced until these are answered:**

1. **Do we want history on new/returning devices in v1 at all,** or is "a new
   device starts fresh" acceptable as the product behaviour (approach A)?
2. **If yes, how much** — all history, the last N days, or the last N messages?
   A bound keeps the transfer and the new device's storage sane.
3. **Mechanism.** Peer-to-peer E2EE transfer (approach B) is the only option that
   preserves "server never holds history" and works with `max_past_epochs = 0`.
   It requires another of the user's devices to be **online** to serve the
   history, and non-trivial client work. Accept those?
4. **Re-add vs fresh link** — should a device re-added after inactivity get the
   same backfill, or keep today's "nothing from the gap" behaviour (it was a
   member before, so there is a privacy/expectation difference)?
5. **Scope of what transfers** — text only, or media too (media blobs expire on
   the server; old media may be ungettable even if the message text transfers)?

## Proto files touched

- **Approach A:** none.
- **Approach B:** a new message kind or RPC for the device-to-device history
  bundle in `proto/vyajena/v1/` (proto-first), plus `protocol/` bounds for the
  window size. Specified only after the owner picks B.

## Impact

- Decision-first: no code until an approach is chosen. The affected areas, by
  approach, are listed under Modified Capabilities. Approach A is an `app/` notice
  only; approach B touches `proto/`, `client/` and the app, and is the larger body
  of work.
