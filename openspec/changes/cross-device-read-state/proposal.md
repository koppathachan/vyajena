## Why

A user's read/seen state does not converge across their devices. The read cursor
(what counts as read, driving unread badges) and the unseen-mentions set
(client-runtime: Unseen mentions) are tracked **per device**, locally. So if Alice
reads a chat on her phone, her tablet still shows it unread and still flags the
same mentions. (By contrast, **mute** already converges — per-chat and whole-app
mute are server-side per-user markers — so the asymmetry is visible: silence a
chat on one device and it is silent everywhere, but read it on one device and it
is still unread elsewhere.) The multi-device review (owner, 2026-12-04) flagged
this as a real state gap.

This is **decision-first** because the sensible mechanisms differ in what the
**server learns**, which is a privacy call only the owner should make.

## What Changes

Exactly one approach from `design.md`, once the owner chooses:

- **A (status quo):** read state stays per device; accept divergent badges.
- **B (server-stored per-user read cursor, own-devices-only):** reuse the presence
  pattern — the server stores a per-user, per-conversation last-read marker and
  delivers it only to that user's own devices. Converges badges. The server learns
  read positions (metadata, never content). **proto-first.**
- **C (peer-to-peer E2EE read-state sync):** devices sync read state to each other
  through a self-addressed signal the server only routes; the server learns
  nothing. More client work. **proto-first.**

## Capabilities

### New Capabilities

<!-- Approach B or C would add a `read-state-sync` capability. Named after the
owner picks an approach. -->

### Modified Capabilities

<!-- Approach A: none (document the per-device behaviour). Approach B/C:
`client-runtime` (the read cursor / unseen-mentions become user-scoped and
converge), plus a proto addition. Left blank until the approach is chosen. -->

## Open decisions

**For the owner — nothing is specced until these are answered. Each carries a
recommendation to accept or override; they are not decided here.**

1. **Is cross-device read convergence worth it for v1,** or is per-device read
   state acceptable (approach A)?
   → *Recommend: defer past v1.* It is polish — divergent unread badges are
   annoying, not broken — and it ranks below the presence fix and the history
   floor. Pick it up once those land.
2. **Privacy.** Approach B lets the **server learn read positions** (a per-user,
   per-conversation last-read sequence — metadata, never message content, like it
   already stores presence and mute). Is that acceptable, or must read state stay
   **zero-knowledge to the server** (approach C, more client work)?
   → *Recommend: approach B (server marker), unless the product promise is
   strict minimal-metadata.* The server already holds presence and mute per user;
   a last-read sequence is the same class of metadata, and B reuses that machinery
   for far less work than C. If the owner wants read state to stay zero-knowledge,
   go C — this is the one decision that flips the whole design, so it is the
   owner's to make.
3. **Which signals converge** — the read cursor only, or also the unseen-mentions
   set? (Mute already converges server-side and needs nothing here.)
   → *Recommend: read cursor only first.* It drives the unread badge, the main
   annoyance; add mentions-seen later if wanted.
4. **Granularity** — a single per-conversation last-read sequence, or finer?
   → *Recommend: a single per-conversation last-read `server_seq`.* It matches the
   existing ordering model and is enough to clear the badge.

## Proto files touched

- **Approach A:** none.
- **Approach B/C:** a new frame/field in `proto/vyajena/v1/` for the read marker
  (server-routed either way), plus `protocol/` if a bound is needed. Specified
  after the owner picks an approach.

## Impact

- Decision-first: no code until an approach is chosen. Approach A documents today's
  behaviour only. Approach B reuses the presence storage/broadcast shape
  (`server/`, `client/`, proto). Approach C is client-heavy (`client/`, proto) and
  keeps the server zero-knowledge.
