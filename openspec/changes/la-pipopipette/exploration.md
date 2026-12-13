# Exploration — Dots and Boxes, the first in-chat game

> Provenance: a code-grounded feasibility survey by a separate explore session,
> folded into this change for the record. `proposal.md` and `design.md` are the
> authority; where they differ from this doc the difference is deliberate — notably
> the owner locked the broader scope (2+ players, DMs **and** named groups,
> bounded-but-configurable board) over this doc's DM-first/fixed-5×5 recommendation
> (its O2/O6). Its O1 (snapshot-per-move) is adopted as design D1b.

**Status:** explore only. Nothing built, no proto/server/core/app change. This
doc captures thinking before a formal proposal. It scopes adding **Dots and
Boxes** as vyajena's first in-chat game and maps it against the real transport,
ordering, backfill and UI surfaces.

---

## 1. The game, as a fact base

```
  •───•   •   •          A line claims an edge between two dots.
  │   │              →   Close the 4th side of a box: you OWN it
  •───•───•   •            AND you move again. Most boxes wins.
      │   │
  •   •───•   •          No hidden state. Whole board is public.
```

- **Origin / public domain.** Invented/published by French mathematician
  **Édouard Lucas** as **"La Pipopipette"** in the 1890s (his *L'arithmétique
  amusante*, 1895; some sources say ~1889). Lucas died **1891**; the work is long
  out of copyright, and game *rules* are not copyrightable in any case. Unlike
  Scrabble (Hasbro/Mattel trademark), there is **no name or board to infringe**.
  Aliases: Dots, Boxes, Pigs in a Pen, Dots and Dashes, Squares. Owner reference:
  https://gametable.org/games/dots-and-boxes ; background:
  https://en.wikipedia.org/wiki/Dots_and_boxes
  → **DECISION PINNED: public-domain, safe to ship in a public repo.**

- **Rules that matter for the data model:**
  - Players alternate claiming one unclaimed edge per turn.
  - Completing the 4th edge of a box → you own that box **and take another turn**
    (so turns are *not* strictly alternating — turn order is derived, not fixed).
  - Game ends when every edge is claimed; most boxes wins; ties possible.
  - **2+ players.** 2 is the natural minimum; a bigger grid scales to 3–4+.

- **Why it's the lightest possible first game:** state is tiny and fully derived
  from an **ordered set of claimed edges + box ownership**. No secrets, no
  shuffles, no hidden hands (contrast Jotto's secret word, which would need a
  commit-reveal protocol). Every honest client derives the identical board from
  the same ordered move log. **No server authority and no secret-commit needed.**

---

## 2. Transport — how a game rides the E2EE stream

### What exists (verified in code)

Every chat payload is the plaintext `Content` inside an MLS `APPLICATION`
envelope. `Content` is a `oneof body` (`proto/vyajena/v1/content.proto:17`):

```
Content { sent_at; oneof body { Text | GroupSettings | Profile
                                | Image | Audio | Delete | Video } }
```

- Only the **Rust core** encodes/decodes `Content`; the **server never sees it**
  and Flutter never sees protobuf (`content.proto:1-5`, config invariant).
- An unknown body decodes as **unset** → core returns `Decoded::Unsupported` →
  `MessageBody::Unsupported` → app shows "needs a newer app version"
  (`client/src/messaging/mod.rs:195-749`). **Forward-compat is already built in.**
- The envelope is **group-agnostic**: the same `APPLICATION` envelope carries a
  message in the lobby, a named group, or a DM. The group is just `group_id`.

### Where a game slots in

```
  proto/vyajena/v1/content.proto
     oneof body { … ; GameMove game_move = 9; }     ← new variant, additive

  client/src/messaging/mod.rs
     encode(): MessageBody::GameMove → Body::GameMove(..)
     decode(): Some(Body::GameMove(m)) → Decoded::GameMove(..)   ← new match arms

  server / protocol / relay:  UNCHANGED.  Server sees opaque ciphertext.
```

→ **DECISION PINNED: a game is a new `Content` body (a game-move envelope),
not a new RPC, not a new stream, not a new message kind.** It reuses the entire
messaging path. The content-free-push invariant is untouched (a game move is an
`APPLICATION` envelope like any other; see §6 for the `silent` flag question).

### Group vs DM anchoring

Because `Content` is group-agnostic, **multiplayer-in-a-group and 2p-in-a-DM are
the same transport** — the difference is only *who the players are* and *how turn
order is modelled*, which lives inside `GameMove`, not in the wire path. This is
what makes "DM first, group later" a pure scope cut, not a re-architecture
(see §5).

---

## 3. Turn ordering & conflict — the determinism story

### What the server guarantees (verified)

- Every accepted envelope gets a **group-wide `server_seq`**, "the next number in
  the group's single sequence" (`messaging.proto:217`, design D8). **The server
  is the authority for ordering** (config invariant). On connect it replays
  everything after the device's cursor **in `server_seq` order** before live
  traffic (`messaging.proto:31-35`).
- **Idempotent dedup** on `(sender device, msg_id)` for ≥7 days
  (`messaging.proto:164-171`).
- **Strict epoch rule:** an envelope is pinned to the group epoch or rejected
  (`messaging.proto:133`, `max_past_epochs = 0`).

### The move log is self-validating

A game's state = **replay all `GameMove` messages for this game in `server_seq`
order**, applying the rules. Each client does this locally; nobody needs to
trust a server or a peer's claim of "the board is X".

```
  seq 41  Alice claims edge e12     → legal (free, her turn)      apply
  seq 42  Bob   claims edge e12     → ILLEGAL (already claimed)   DROP
  seq 43  Bob   claims edge e07     → legal (his turn)            apply
  seq 44  Alice claims edge e08     → closes a box → keeps turn   apply
  seq 45  Bob   claims edge e09     → ILLEGAL (not his turn)      DROP
```

- **Two clients claim the same edge (async/out-of-order delivery):**
  `server_seq` **totally orders** them. The lower `server_seq` wins; every honest
  client rejects the later one identically. No tiebreak on sender needed — the
  server already linearized them. (`server_seq` is strictly monotonic per group,
  so there is never a tie to break.)
- **Out-of-turn / illegal move (buggy or cheating client):** every honest client
  **validates each move against the replayed state** (is this sender a player? is
  it their turn? is the edge free?) and **drops** an illegal one locally. The
  server stays blind — it can't validate (it never sees `Content`), and it
  doesn't need to. A modified client can only make *itself* wrong; it cannot
  corrupt an honest peer's board.

→ **DECISION PINNED: ordering = `server_seq`; validation = client-side replay;
no server game logic.** Determinism comes for free from the existing single
sequence. Note the contrast with media: a missing *chat* message is a tolerable
gap, but game state is **derived**, so §4 (reconstruction) is where the real risk
lives.

### "Whose turn" is derived, not stored

Because completing a box grants another turn, turn order can't be a fixed
alternation. It is **recomputed from the log**: replay moves; whoever made the
last move keeps the turn iff that move closed ≥1 box, else the next player is up.
Fully deterministic from the ordered log — no separate "turn token" message.

---

## 4. Reconstruction — the real open problem

A game is only as reconstructable as its move log. Three device situations:

```
  (a) Present member, reconnects     → server catch-up replays seq>cursor   ✅ OK
  (b) Re-added after inactivity      → RemovedNotice; missed window NOT kept ⚠️
  (c) Newly-linked device (no hist.) → device-history-sync (peer backfill)  ⚠️
```

- **(a)** is fine: the connect catch-up is ordered by `server_seq` and lossless
  up to the device's cursor. A member who was online for the whole game rebuilds
  the board exactly.
- **(b)/(c)** hit the **known new-device backfill gap.**
  `device-history-sync` (built, **not merged — owner-hold**, note
  `device-history-sync-impl-2026-12-07`) backfills a **new/re-added device** but:
  - it is **bounded**: `MAX_RECENT_WINDOW = 500` most-recent messages
    (`protocol/src/device_history_sync.rs:18`);
  - it is **peer-to-peer and best-effort**: needs an **online source device of
    the same user**; if none is online the bundle is simply dropped and the
    joiner re-requests later (design B2);
  - it is **interleaved with chat**: game moves share the window with every text
    / image / sticker message.

**Why this is worse for a game than for chat:** a partial move log produces a
*wrong* board, not a visible gap. If 500 recent messages don't include the game's
first move (an active chat buried it), a late device **cannot** rebuild the board
— and has no way to know it's wrong.

### The fix that dissolves the gap: self-contained state per move

Dots-and-Boxes state is **tiny and bounded** (a 5×5-box board = 40 edges = 40
bits claimed + 25 box owners + whose-turn + score — well under a few hundred
bytes). So each `GameMove` can carry the **full board snapshot** *plus* the
single edge just claimed and a monotonic `move_number`:

```
  GameMove {
    game_id;               // 16 bytes, identifies one match
    move_number;           // monotonic per game, for idempotent ordering
    claimed_edge;          // the single delta, for validation by present peers
    board_snapshot;        // full claimed-edges bitmap + box owners + turn + score
  }
```

- A **present peer** validates the `claimed_edge` delta against its replayed
  state (full anti-cheat).
- A **late joiner** that holds only the *latest* `GameMove` in the window trusts
  its `board_snapshot` and renders immediately — it accepts it can't retro-audit
  moves it never saw. For a casual game between friends in an E2EE chat, where
  the board is public and both players watched it live, **this is an acceptable
  trust degradation**, and it removes the dependency on a complete log.

→ **RECOMMENDATION (needs owner OK): snapshot-per-move.** It makes a game
reconstructable from *any one* recent game message, so it rides the existing
backfill with no game-specific catch-up. The alternative (pure delta log +
game-specific full backfill) is more faithful to anti-cheat but couples the game
to the unmerged, bounded, best-effort `device-history-sync` and needs new
machinery. Snapshot-per-move is the lighter, more robust v1. **Open question O1.**

---

## 5. UI surface — where the game lives

The chat shell is `app/lib/chat/` with per-kind message tiles
(`image_bubble.dart`, `video_bubble.dart`, `audio_bubble.dart`,
`sticker_*.dart`, `message_tile.dart`) and screens `chat_screen.dart`,
`dm_screen.dart`, `group_screen.dart`. An **Arcade theme already ships**
(`app/lib/app/arcade/`, and it is the default theme) — a game extends a
committed aesthetic, not a new one.

```
  Option A  in-thread game card (like image/video bubble)   ← RECOMMENDED
            message_tile renders a GameMove as a board card;
            tap → expands to an interactive board overlay;
            board updates live as new GameMove messages stream in.

  Option B  dedicated game screen launched from the thread
            more screen real estate, but detaches the game from the
            conversation and needs new navigation + a "games" entry point.

  Option C  attachment picker entry ("＋ → Game") to start a match,
            then renders as Option A.  (A and C compose: C starts, A shows.)
```

→ **RECOMMENDATION: A + C.** Start a match from the composer's attachment
affordance (where picture/voice/video/sticker already live), render it as an
in-thread card that expands to a board. It reuses the `message_tile` dispatch
pattern, keeps the game anchored to the conversation and its move log, and
inherits the Arcade look. **Open question O4** (card-vs-screen) left for the
owner. No app code written here — this is the surface map only.

---

## 6. Scope cuts for v1 (recommendations)

| Axis | v1 recommendation | Why | Defer |
|---|---|---|---|
| Players | **2-player in a DM** | DM = exactly 2 members → turn order trivial, no "player vs spectator", no join/invite-to-game modelling | multiplayer-in-group (slice 2) |
| Grid | **one small fixed size (e.g. 5×5 boxes)** | smallest state, fastest game, no config UI | a size choice (slice 2) |
| State model | **snapshot-per-move** (§4) | reconstructable from one message; dodges backfill gap | pure delta log + game backfill |
| Anti-cheat | **client replay validation; present peers full, late joiners trust snapshot** | casual game, public board, E2EE friends | cryptographic move proofs |
| Transport | **new `GameMove` `Content` body** | reuses messaging path end-to-end | per-game RPC / stream |
| Push | a game move is a normal `APPLICATION` envelope | — | decide `silent` (O3) |

The DM-first cut is a genuine simplification: a named group has N members, which
forces modelling *which* members are the two (or more) players, how a third
member spectates, and how a game is proposed/accepted — all of which disappear
when the conversation itself has exactly two people.

---

## 7. Open questions for the owner (recommendation first)

- **O1 — State model: snapshot-per-move (rec) vs pure delta log.**
  Snapshot-per-move makes late/newly-linked devices reconstructable without
  game-specific backfill and without depending on the unmerged
  `device-history-sync`. Cost: a late joiner trusts a snapshot it can't
  retro-audit. Recommend snapshot-per-move for v1.

- **O2 — First scope: 2p-in-a-DM (rec) vs multiplayer-in-a-group.**
  DM-first removes player/spectator/invite modelling. Recommend DM-first.

- **O3 — Push behaviour: mark game moves `silent` (rec) or alert like a text?**
  A game move isn't a "new message" in the chat sense. Marking `GameMove`
  `silent=true` (`messaging.proto:199-207`) keeps it from firing a wake push,
  matching profile/settings/delete control bodies. Recommend `silent`; it keeps
  the content-free-push invariant clean. (Owner may want *your move* to alert —
  a UX call.)

- **O4 — UI: in-thread card (rec) vs dedicated screen.** §5.

- **O5 — Resign / abandon / timeout.** Does a half-finished game need an explicit
  "resign" move, or does it just sit unfinished? Recommend a simple `resign`
  variant of `GameMove` for v1; no timers.

- **O6 — Grid size: one fixed 5×5 (rec) vs a size choice.** §6.

- **O7 — One live game per conversation (rec) vs many?** `game_id` already allows
  many, but v1 can cap at one active game per DM for a simple UI. Recommend one.

- **O8 — Does this want a reusable "games" framework now, or just Dots & Boxes?**
  The `GameMove` body could be game-agnostic (a `game_type` enum + opaque
  per-game state) to make the *second* game cheap. Recommend keeping the body
  **Dots-and-Boxes-shaped but with a `game_type` field reserved**, so slice 2
  games extend rather than replace. Avoid building the framework before the
  second game exists.

---

## 8. What's settled vs what's not

```
  SETTLED (pin into a proposal)            OPEN (owner decides)
  ────────────────────────────            ─────────────────────
  ✓ public-domain, repo-safe              ? O1 snapshot vs delta log
  ✓ new GameMove Content body             ? O2 DM-first vs group
  ✓ no server authority / no RPC          ? O3 push silent?
  ✓ ordering via server_seq               ? O4 card vs screen
  ✓ client-side replay validation         ? O5 resign/timeout
  ✓ forward-compat (Unsupported)          ? O6 grid size
  ✓ reuses full messaging path            ? O7 one game or many
                                          ? O8 framework now or later
```

**The core architectural bet:** because the board has no hidden state and is
tiny, the hardest real problem is **reconstruction on a new device** (§4), and
snapshot-per-move dissolves it. Everything else the existing transport already
gives for free.

---

## 9. Dependencies & interactions

- **`device-history-sync`** (unmerged, owner-hold): snapshot-per-move (O1)
  **removes the hard dependency** on it. If the owner prefers a pure delta log,
  the game's correctness becomes coupled to that change merging *and* to its
  500-message bounded window — a reason to prefer snapshot-per-move.
- **`lobby-multi-group` / `dms`** (shipped): provide the DM and named-group
  conversations the game anchors to. DM-first (O2) rides `dms`.
- **`delete-messages`** (shipped): a `Content.Delete` can target any message by
  `(sender, msg_id)`. Deleting a `GameMove` would corrupt a delta log but is
  harmless under snapshot-per-move (a later snapshot supersedes it) — another
  point for O1 = snapshot. Worth an explicit spec scenario either way.
- **Arcade theme** (shipped): the game inherits it; no new visual system.
- **Protocol version:** a new `Content` body is additive and decodes as
  `Unsupported` on older clients, so a protocol-version bump is likely **not**
  required (confirm during proposal, mirroring how Audio/Video bodies shipped).
