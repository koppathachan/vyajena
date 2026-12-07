## Context

- The unified Chats list comes from `app-shell` (pending): today it is
  **rank-ordered** — `chat_list_screen.dart` `_arranged()` bands rows (lobby 0, open
  groups 1, open DMs 2, closed groups 3, closed DMs 4) and within a band keeps the
  core's original index. The header comment claims "newest message first" but the
  code does not sort by time.
- `ChatSummary.lastMessageAtMs` already exists and already drives each row's
  timestamp (`_trailing` → `listTimeText`), so activity sort needs no new data.
- App avatars are round hashed monograms generally (`shell/avatars.dart`); the lobby
  and named groups currently reuse that monogram treatment, which makes them hard to
  tell apart from DMs.

## Goals / Non-Goals

**Goals**
- The Chats list reads like a message list: most-recently-active conversation first.
- The lobby is findable without being pinned, through distinct styling, not position.
- A group / the lobby is recognisable at a glance versus a DM, at a tighter density.
- Zero wire / server / core change.

**Non-Goals**
- The Contacts tab's inline `about` and YOU / ADMIN badges — a separate Contacts-tab
  change (they modify a different requirement).
- A group `about` (none exists in the contract).
- Exact pixel density, rotation timings and avatar artwork (implementation-time
  tokens / tuning / assets).

## Decisions

### D1. Order by last activity; lobby not pinned *(owner, 2026-12-03)*

- Sort every row by `lastMessageAtMs` descending. The lobby, named groups and DMs
  interleave by time; **the lobby is not pinned**. A conversation with no messages
  yet sorts to the bottom of the active rows (its `lastMessageAtMs` is absent / zero).
- Closed DMs keep their existing treatment: greyed, below the active rows, with the
  swipe-to-remove affordance from `delete-messages`. (The owner left "closed DMs
  under activity sort" open; keeping the current sink-to-bottom behaviour is the
  low-risk default — confirm with the owner if a different ordering is wanted.)

```mermaid
flowchart LR
  subgraph Before["Before — rank bands"]
    L0["lobby (pinned)"] --> G0["groups"] --> D0["DMs"] --> C0["closed DMs (grey)"]
  end
  subgraph After["After — by lastMessageAtMs desc"]
    A1["most recent (DM / group / lobby)"] --> A2["…"] --> A3["least recent active"] --> C1["closed DMs (grey, bottom)"]
  end
```

### D2. Lobby stays distinct without pinning *(owner D1 rationale)*

- Findability moves from position to styling: the lobby row keeps an **italic name**
  and a **tint**, plus its own system avatar (D3). The earlier "system" pill is
  **removed** (owner D6b — it served no purpose once the row is otherwise distinct).

### D3. Distinct group & lobby avatars *(owner D7)*

- A **named group** avatar is visibly distinct from a DM's single-letter monogram —
  a multi-tile / people treatment with a drop-shadow, not a letter.
- The **lobby** avatar is a distinct system tile (a large hash on its own tile).
- Both must read unmistakably as group / lobby at the compact density. Exact artwork
  and colours are assets, not normative spec; the lobby's coral and the group hues
  are intentional **non-token accents** (verified against `arcade/tokens.dart`, owner
  D11) that mimic the app's per-user hashed avatar colour.

### D4. Compact row density *(owner D8)*

- The rows use a tighter, tunable density. The owner leaned toward a very dense
  default (demo slider explored roughly −2 px…14 px of inter-row padding, default
  near −2 px). The spec requires a **compact density**; the final numeric value is a
  shared density token chosen at implementation from the demo.

### D5. Single-line rows with an inline, rotating DM subtitle *(owner, 2026-12-03 — resolved)*

The owner resolved the DM-subtitle conflict in favour of **rotation**, superseding
`about-chat-list`'s static "about instead of preview". The row is a **single line**:
the subtitle sits inline beside the name (muted, ellipsised), not on a second line.
Per-row subtitle rule:

| Row type                         | Inline subtitle                                              |
| -------------------------------- | ----------------------------------------------------------- |
| Open DM, peer has `about`        | **rotates**: preview → `about` (italic) → preview, repeating |
| Open DM, no `about`              | last-message preview only, no rotation                      |
| Named group                      | last-message preview only, no rotation (no group `about`)   |
| Lobby                            | a **fixed label** (demo: "Everyone in the group")           |
| DM, closed                       | existing greyed / swipe-to-remove treatment                 |

- **Rotation:** each DM-with-`about` row opens on the last-message preview, switches
  to the `about` after a short on-screen delay, then back, repeating. Timing is
  **staggered per row** so rows do not flip in unison. Demo values (tuning, not
  normative): 2–6 s initial delay, 4–8 s interval, ~0.22 s opacity cross-fade.
- **Supersession:** `about-chat-list` still carries the older "Contact about as the
  DM subtitle" requirement (static `about`, second line). That is now superseded by
  this rotation. This change does **not** edit `about-chat-list`'s files; the
  reconciliation note below records that its DM-subtitle requirement should be
  retired in favour of this one at archive (flagged to the tracker for the owner's
  sibling change).

### D6. Contacts tab is a separate change

- The owner also wants the Contacts tab to show each member's `about` inline (blank
  if none) and YOU / ADMIN badges. That modifies the **Contacts tab** requirement,
  not **Chats list**, so it is a separate change and not specced here.

## Notes on sequencing

- `app-shell` is a **pending** change, not yet archived into `specs/`, so this change
  **MODIFIES** the `app-shell` **Chats list** requirement as it stands in that
  pending change (mirroring how `shell-nav-consistency` modifies pending `app-shell`
  requirements). `openspec validate --strict` passes on this form.
- **Reconciliation at archive:** `app-shell`, `about-chat-list` and this change all
  touch the one **Chats list** requirement. This change now defines the whole
  Chats-list row (order, density, avatars **and** the inline subtitle), and its
  rotation **supersedes** `about-chat-list`'s static "Contact about as the DM
  subtitle". At archive, `about-chat-list`'s DM-subtitle requirement should be retired
  in favour of this one so the spec reads a single coherent row definition. This is
  flagged to the tracker (the owner's sibling change) rather than edited here.

## Owner demo feedback (2026-12-03)

- **Long names were cut short.** The single-line row gave the name at most 60% of the
  line, so "Saturday morning hiking and breakfast crew" showed as "Saturday morning…".
  The owner's reference demo let a long name wrap. Spec fixed: a name too long for its
  share is shown whole on up to two lines, the inline subtitle flowing on after the
  name's last line (beneath it when that line leaves under 64 px); only a name past
  two lines is ellipsised. A short name keeps the one-line row. `InlineTitle` is
  shared, so Contacts rows get the same treatment.
