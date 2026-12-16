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

### D2 (5b) Subtitle under the name — OWNER DECIDED: option (ii)
The owner (Akhil, 2026-12-08) chose **option (ii)**: drop the inline-beside-name
treatment and show the subtitle on its own line **under** the name, the
conventional chat-list layout — name one line, subtitle up to two lines,
ellipsised. This intentionally reverses the single-line/inline choice of the
just-merged `chat-list-activity-order` / `contacts-inline-about-badges`; the owner
accepts the reversal, and the tracker should retire those superseded scenarios at
archive.

`InlineTitle` is the single shared seam (both lists route their name + subtitle
through it), so the change is contained there:

- `InlineTitle` becomes `Column(mainAxisSize: min)` of a one-line, ellipsised name
  row (with its `leading` marks) and, when a subtitle is given, the subtitle below
  it. The old `LayoutBuilder` / `TextPainter` measurement, the `nameShare` and
  `inlineSubtitleMinWidth` tokens, and the inline/stack/flow branches are removed —
  the subtitle is always under the name now.
- `InlineAbout` (the Contacts `about`) goes `maxLines: 1 -> 2`.
- The Chats-list rotating DM subtitle (`RotatingSubtitle`, preview ↔ about) keeps
  **one line each side**. It cross-fades with an `AnimatedSwitcher` that shows one
  child at a time, so a two-line `about` against a one-line preview would make the
  row height jump on every rotation. One line each keeps the cross-fade smooth; a
  DM peer's full `about` is already visible in full on their member profile (D1).
  So "up to two lines" applies to the static Contacts `about`, not the rotating
  Chats-list subtitle.

The two list screens (`chat_list_screen.dart`, `contacts_tab.dart`) are unchanged —
they already hand their subtitle to `InlineTitle`.

## Risks
- None for 5a — it only surfaces a value the screen already has.
- 5b reverses the merged inline-subtitle design on purpose (owner-approved). It is
  confined to `inline_title.dart`, independent of the chat-list-performance and
  video-audio-playback changes, so it stays independently reviewable/revertable.
  The redesign tests that pinned the inline-beside-name layout are updated to pin
  the under-the-name layout instead.
