## 0. Before starting

- [x] 0.1 Owner asks (Akhil, 2026-12-08): show a contact's about on their profile
      (5a); let the list subtitle show two lines (5b).
- [ ] 0.2 Owner to decide 5b's shape (inline-wrap-to-2 vs two-line-under-name) —
      flagged to the tracker; 5b held until decided.

## 1. App — member profile about (5a)

- [ ] 1.1 `app/lib/members/member_profile_screen.dart`: show the member's `about`
      under the name/device-count when set (from `core.profile`/`UserNames`),
      nothing when unset; muted status-line style. Tests `app-shell/member-profile`.

## 2. App — two-line list subtitle (5b) — HELD until 0.2 is decided

- [ ] 2.1 (held) Add the 5b spec delta: MODIFY `app-shell` "Chats list" and
      "Contacts tab" for a two-line (ellipsised) inline subtitle, per the owner's
      chosen shape.
- [ ] 2.2 (held) Implement in `inline_title.dart` (+ the two list screens) per the
      chosen option; tests for the two-line subtitle.

## 3. Tests

- [ ] 3.1 `app/test/members/`: Bob's profile shows his `about`; Carol's (no about)
      shows no status line. `// spec: app-shell/member-profile`.

## 4. Checks

- [ ] 4.1 `cd app && flutter analyze` (warnings = errors) and `flutter test` green.
- [ ] 4.2 `openspec validate contact-about-visibility --strict` passes.
