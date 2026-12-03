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
- The per-row subtitle **content** (DM `about`, rotation, lobby label, contacts
  `about`) — owned by `about-chat-list`, blocked on an open owner decision.
- Exact pixel density and avatar artwork (implementation-time tokens / assets).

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

### D5. Subtitle content is out of scope here

- This change does **not** change what the subtitle says. The requirement keeps the
  last-message preview wording and defers the subtitle-content rule to
  `about-chat-list`. This avoids pre-empting the open owner decision below.

## Open owner decision tracked elsewhere (DM-subtitle content)

`about-chat-list` currently specs a DM row showing the peer's `about` **instead of**
the last-message preview (a second subtitle line). The owner's latest demo instead
shows a **single-line** row (name + muted about/preview **inline**, like Contacts)
with the inline text **rotating** between the last message and the peer's `about` on
staggered per-row timers (opens on the last message, drifts to `about`, back again).
These are two different designs for one row. The owner must pick before that part is
finalised; the chosen behaviour then folds into `about-chat-list`. It is **not**
specced here.

## Notes on sequencing

- `app-shell` is a **pending** change, not yet archived into `specs/`, so this change
  **MODIFIES** the `app-shell` **Chats list** requirement as it stands in that
  pending change (mirroring how `shell-nav-consistency` modifies pending `app-shell`
  requirements). `openspec validate --strict` passes on this form.
- **Reconciliation at archive:** `app-shell`, `about-chat-list` and this change all
  touch the one **Chats list** requirement. Whichever archives last folds order +
  density + avatars (here) and the subtitle-content rule (`about-chat-list`) into the
  single requirement so the spec reads one coherent row definition.
