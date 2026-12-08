## Context

`member_profile_screen.dart` already loads the member via `UserNames` (which caches
`displayName` + `about` from `CoreService.profile`). It renders avatar, name and
device count but never reads `about`. The lists render `about` inline via
`InlineTitle`/`InlineAbout` (`inline_title.dart`), single-line (`maxLines: 1`).

## Decisions

### D1 (5a) Show `about` on the member profile
Add the member's `about` under the name/device-count line, using the value already
in `UserNames.about(user)` (or a direct `core.profile(user).about` in `_load`).
Show nothing when it is null/empty — no empty label, no placeholder. Pure
presentation; no core/bridge change. Styled as a muted status line, centred like
the rest of the profile header.

### D2 (5b) Two-line list subtitle — PENDING OWNER DECISION
The owner wants the lists' inline subtitle to show two lines. This reverses the
single-line choice the just-merged `chat-list-activity-order` /
`contacts-inline-about-badges` made, so it is a design decision, not a tweak:

- Option (i) keep the inline-beside-name layout, but when the subtitle is given its
  own line (the `Column(name, sub)` branch in `InlineTitle`, or the short-name
  side-by-side branch) allow `maxLines: 2` on the subtitle.
- Option (ii) drop the inline treatment for the subtitle and show it as a
  conventional two-line line under the name (closer to a standard list tile).

Both are small code changes once chosen; (i) is less disruptive to the merged
design. The spec delta for 5b (MODIFY "Chats list" + "Contacts tab") is added once
the owner picks. Flagged to the tracker 2026-12-08. **This change ships 5a now; 5b
is held.**

## Risks
- None for 5a — it only surfaces a value the screen already has.
- 5b interacts with the merged inline-subtitle design and the rotation; it is held
  behind the owner decision precisely to avoid guessing.
