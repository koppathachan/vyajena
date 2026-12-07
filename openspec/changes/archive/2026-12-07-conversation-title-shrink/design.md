## Context

- `shell-nav-consistency` (landed) already modified the Conversation screen: its app
  bar shows "back, the group or peer avatar, a title and subtitle", the overflow menu
  was trimmed to conversation-scoped actions, the standalone members list was retired,
  and the device count moved to the **member profile**.
- So the app bar's members / presence **subtitle** is now stale — the information it
  used to lean on lives elsewhere — and a long group or peer name still overflows the
  single-line title.
- The owner demoed an "Open group" / "Open DM" header that wraps the title to two
  lines, shrinks it to a readable floor and caps the length.

## Goals / Non-Goals

**Goals**
- Give the conversation name room (two lines) and a readable minimum size.
- Prevent an over-long name from overflowing or shrinking illegibly (cap + ellipsis).
- Remove the now-redundant members / presence subtitle.
- Zero wire / server / core change.

**Non-Goals**
- Day separators (separate change `conversation-day-separators`).
- The overflow menu (already trimmed) or any other app-bar action.
- Theme gating — Arcade is the app theme now, so there is nothing to gate against.

## Decisions

### D1. Two-line, shrinking, capped title *(owner, 2026-12-03)*

- The title (named group name or DM peer name) wraps to **at most two lines**.
- It may auto-shrink to fit but only to a **readable floor** (~11 px); it never goes
  smaller.
- An over-long name is **capped** (~44 characters) and **ellipsised** beyond the cap,
  so two lines plus the floor cannot be defeated by an extreme name.
- The ~11 px floor and ~44 char cap are tuning values from the demo; the normative
  rule is the behaviour, not the exact numbers.

### D1a. Three-line title *(owner, 2026-12-07 — supersedes the two-line part of D1)*

- Reason: in use, two lines still truncated long group / DM names with an ellipsis
  too readily; the owner asked for the title to **wrap to at most three lines**
  before ellipsising.
- The title now wraps to **at most three lines** (was two). The readable-floor shrink
  and the cap-and-ellipsise behaviour are unchanged in kind.
- The length cap was raised to ~66 characters (from ~44) — ~3 lines' worth at ~22
  chars/line — so the cap does not trim a name before the third line is used. Still a
  tuning value, not normative; the normative rule is the three-line wrap.
- Everything else in D1 (shrink to a readable floor, body-font fallback, cap +
  ellipsise past the cap) stands.

### D2. Drop the members / presence subtitle

- The app bar shows the title and **no** members/presence subtitle. Member and device
  information is reached from the member profile (`shell-nav-consistency`).

## Notes on sequencing

- `app-shell` is a **pending** change, not yet archived into `specs/`. This change
  **MODIFIES** the **Conversation screen** requirement in the form
  `shell-nav-consistency` left it (the latest version of that requirement), mirroring
  how `shell-nav-consistency` itself modifies pending `app-shell` requirements.
  `openspec validate --strict` passes on this form.
- `conversation-day-separators` only **ADDS** a separate requirement, so it does not
  MODIFY the same requirement as this change — no stacked-MODIFY conflict between the
  two conversation changes.
- **Reconciliation at archive:** whichever of `app-shell` / `shell-nav-consistency` /
  this change archives last folds the title + no-subtitle rule into the single
  **Conversation screen** requirement.

## Owner demo feedback (2026-12-03)

- **Long header cut short.** In the pixel heading font, "Saturday morning hiking and
  breakfast crew" (42 characters, under the 44 cap) did not fit two lines even at the
  11 px floor on a phone, so it ended "break…". Lowering the floor would make the
  pixel font unreadable. Instead, spec fixed: a name within the cap is shown whole. When
  the heading font cannot fit two lines at the floor, the title switches to the
  narrower body font (bold, the heading's offset shadow at half its offset) and shrinks
  the same way. Only a name that fails in both fonts, which in practice is one past
  the cap, ellipsises.
