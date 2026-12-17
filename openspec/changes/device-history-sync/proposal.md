## Why

Live messages already fan out to all of a user's devices (message-delivery:
Per-device queues — "one entry per active member device other than the sender",
including the sender's own other devices). But **past** messages do not: a newly
**linked** device joins at the current epoch via its Welcome and sees an empty
chat, and a device **re-added after inactivity** is told "messages from while it
was inactive SHALL NOT be delivered to it" (group-membership: Automatic re-add).
So a user's second phone, or a phone back from a drawer, shows none of the history
the first phone holds. Empirically confirmed on real hardware (2026-12-05): a 12
mini linked as a user's second device joined every conversation showing "No
messages".

The owner's goal is seamless device-switching: pick up a conversation on another
device and continue it. History backfill is the blocker. Two invariants forbid the
obvious server replay, so backfill must be done the one invariant-respecting way:

- **`max_past_epochs = 0`** — a device cannot decrypt any epoch before the one it
  joined, so the server cannot replay old ciphertext to it.
- **"The server is the authority for routing, ordering and membership, never
  history."** — history lives only in each device's sealed local SQLite.

## Owner decisions (2026-12-05)

This was a decision-first proposal; the owner has now resolved every open
decision, so it is build-ready:

1. **Backfill in v1: YES** — not just the "empty is explained" floor; actually
   copy history to a new/returning device.
2. **How much: ASK THE USER** — at link time the user chooses *full history* or
   *recent only* (a bounded window). Full is cheap because it is text-only (see
   below), so offering the choice costs little; the bound mainly caps transfer time
   for heavy accounts.
3. **Mechanism: peer-to-peer E2EE, relay-forwarded** (approach B). The joining
   device is already a full MLS group member after linking (device-identity:
   `approve_link` → `LinkDevice` + KeyPackages + MLS Add), so an online source
   device of the same user encrypts a history bundle to it and sends it through the
   existing per-device delivery queue; the server routes ciphertext only. A source
   device MUST be **online**; transfer is tied to the new-device-add moment (which
   guarantees the adding device is online). **proto-first.**
4. **Re-add == fresh link** — a device re-added after inactivity gets the same
   backfill (reuses the same "I just (re)joined a group and have no local history
   for it" trigger).
5. **Text + blob references, no media bytes.** The bundle carries message text and
   metadata plus blob *references*, never blob bytes. Consequence the owner
   accepts: the server `blob_ttl` is 7 days (blob-store) and blobs are single-copy
   and purged on delete, so a reference to media older than ~7 days (or deleted)
   is a dead link — the joining device shows "media unavailable". **Text history is
   complete and permanent; old media is best-effort.**

## Owner decisions (2026-12-17)

Review of the built core against this spec:

6. **Always full history; no link-time choice.** Supersedes decision 2. Text-only
   bundles are small, so every join copies the whole history, chunked. The
   link-time screen is dropped and "full" is no longer capped by the recent
   window.
7. **The joiner copies the source's read mark.** The bundle carries how far the
   source has read; backfilled messages up to there arrive read, the rest unread.
   Otherwise a new device shows every backfilled message as unread.
8. **Backfilled game events replay into the game log** (spec fix, not a policy
   choice). A game started before the device joined is playable on it, so a
   pre-join invite no longer leaves the starter waiting.

## What Changes

- **Build-ready floor (unchanged, still shipped):** a joining device that has no
  earlier history for a conversation SHALL make that clear rather than present a
  silently empty chat. This is also the fallback whenever no source device is
  online. App-only.
- **History backfill (approach B, now build-ready):** a new capability
  `device-history-sync` — a joining device requests backfill for each group it is
  a member of but has no local history for; an online same-user device answers
  with a bounded, E2EE, device-targeted history bundle (text + blob references);
  the server routes ciphertext only and deletes the bundle once delivered.
- **Full history, read mark, games:** every request asks for full history; the
  bundle carries the source's read mark; backfilled game events feed the game log
  exactly as live ones do.

## Capabilities

### New Capabilities

- `device-history-sync`: peer-to-peer, E2EE, relay-forwarded history backfill to a
  joining (freshly linked or re-added) device of the same user.

### Modified Capabilities

- `app-ui`: the floor notice and "media unavailable" rendering for a transferred blob reference whose blob has
  expired or been purged.

## Proto files touched

- A new device-targeted history request and history bundle message in
  `proto/vyajena/v1/` (proto-first), carried as a control/application kind the
  server relays to a single device, plus a `protocol/` maximum chunk size. The
  payload gains the source's read mark (`read_up_to_seq`, additive).

## Impact

- `proto/` (new messages + `protocol/` bounds), `client/` (join trigger, select +
  bound + encrypt + send on the source; receive + merge + de-dup on the joiner),
  `app/` (floor notice, unavailable-media rendering). Server
  change is routing only — it already queues per device; it never sees plaintext.
