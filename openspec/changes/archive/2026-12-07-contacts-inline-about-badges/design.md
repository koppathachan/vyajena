## Context

- The Contacts tab comes from `app-shell` (pending) and was modified by
  `shell-nav-consistency` (landed): it lists members with an avatar and name, an
  `admin` badge and a "you" marker, and tapping another member opens their **member
  profile** (where the device count now lives). `contacts_tab.dart` row subtitle was
  previously `devicesText(m.devices.length)` ("N devices"); that has moved to the
  profile.
- Each member owns a `Profile { display_name, about }` (`message-content`), and the
  app already receives it, so `about` is in hand with no new fetch.
- `chat-list-activity-order` defines the single-line, inline muted subtitle treatment
  for the Chats list; Contacts reuses the same treatment for a consistent list look.

## Goals / Non-Goals

**Goals**
- A contact row reads as the person: their `about` inline beside the name.
- YOU / ADMIN markers have fixed, distinct positions on the avatar.
- The device count stays off the row (it is on the profile already).
- Zero wire / server / core change.

**Non-Goals**
- The Chats-list rows (`chat-list-activity-order`) or the member profile
  (`shell-nav-consistency`).
- A rotation on the Contacts row — contacts show `about` only (there is no
  per-contact "last message" to rotate to).
- Invite / create-group / replace-user behaviour (unchanged).

## Decisions

### D1. `about` inline, blank when none *(owner, 2026-12-03)*

- Each contact row shows the member's `Profile.about` inline beside the name, muted
  and ellipsised, the same single-line treatment as the Chats list. When the member
  has set no `about`, the subtitle is **blank** (no placeholder, no "N devices").

### D2. YOU / ADMIN marker placement *(owner, 2026-12-03)*

- The current user is marked with a **"YOU"** tag at the avatar's **top-left**.
- The admin is marked with an **"ADMIN"** tag at the avatar's **bottom-right**.
- The two are visually distinct from each other. The demo used a filled accent tag
  for YOU and a green tag for ADMIN; colours are non-normative (the green is an
  intentional non-token accent, consistent with the demo palette verification).

### D3. No device count on the row

- The device count is **not** shown on the Contacts row; it lives on the member
  profile, where `shell-nav-consistency` already moved it. A member with no `about`
  therefore shows a blank subtitle, not "N devices".

## Notes on sequencing

- `app-shell` is a **pending** change, not yet archived into `specs/`. This change
  **MODIFIES** the **Contacts tab** requirement in the form `shell-nav-consistency`
  left it (the latest version), mirroring how `shell-nav-consistency` itself modifies
  pending `app-shell` requirements. `openspec validate --strict` passes on this form.
- **Reconciliation at archive:** `app-shell`, `shell-nav-consistency` and this change
  all touch the one **Contacts tab** requirement. Whichever archives last folds the
  inline `about` + YOU/ADMIN placement (here), the tap-opens-profile rule
  (`shell-nav-consistency`) and the base list into a single requirement. The tracker
  coordinates this cross-change collision (the same handoff as the Chats-list /
  `about-chat-list` fold).

## Owner demo feedback (2026-12-03)

- **Tags too large.** The YOU / ADMIN tags shrink to the demo's scale: 5 px type, a
  thinner (0.75 px) sketched border and tighter padding. The spec now says "small",
  small enough not to cover the avatar.
- **Admin actions as a square.** The four admin actions (Invite a user, Invites, New
  group, Remove a user) were four list rows; they are now a square of four square
  tiles, two by two, at the top of the tab (at most 248 px wide, centred), each an
  icon over its label. When the server offers no named groups, New group is left out
  and the fourth slot stays empty, so the block keeps its square shape. Spec updated
  to match (a new requirement sentence and scenario); the action keys are unchanged.
- **Tags on the Chats list:** asked about and withdrawn by the owner (your own account
  is never a Chats row), so nothing changes there.
