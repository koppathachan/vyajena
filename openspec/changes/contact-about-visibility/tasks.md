## 0. Before starting

- [x] 0.1 Owner asks (Akhil, 2026-12-08): show a contact's about on their profile
      (5a); let the list subtitle show two lines (5b).
- [x] 0.2 Owner decided 5b's shape: option (ii) — two lines under the name, the
      conventional chat-list layout; supersedes PR #100's inline placement.

## 1. App — member profile about (5a)

- [x] 1.1 `app/lib/members/member_profile_screen.dart`: show the member's `about`
      under the name/device-count when set (from `core.profile`/`UserNames`),
      nothing when unset; muted status-line style. Tests `app-shell/member-profile`.

## 2. App — subtitle under the name (5b)

- [x] 2.1 Spec delta: MODIFY `app-shell` "Chats list" and "Contacts tab" so the
      subtitle sits on its own line under the name (one-line name, up-to-two-line
      subtitle), superseding the inline-beside-name placement.
- [x] 2.2 `app/lib/shell/inline_title.dart`: `InlineTitle` stacks the subtitle
      under a one-line name (drop the inline measurement, `nameShare`,
      `inlineSubtitleMinWidth`); `InlineAbout` → `maxLines: 2`. The Chats-list
      rotating DM subtitle keeps one line each side (smooth cross-fade). The two
      list screens are unchanged.
- [x] 2.3 Update the redesign/contacts-row tests that pinned inline-beside-name to
      pin under-the-name.

## 3. Tests

- [x] 3.1 `app/test/members/`: Bob's profile shows his `about`; Carol's (no about)
      shows no status line. `// spec: app-shell/member-profile`.
- [x] 3.2 `app/test/members/contacts_row_test.dart`: Bob's `about` shows under the
      name, up to two lines. `app/test/chat/chat_list_redesign_test.dart`: the
      Chats-list subtitle sits under the name. `// spec: app-shell/chats-list`,
      `app-shell/contacts-tab`.

## 4. Checks

- [x] 4.1 `cd app && flutter analyze` (warnings = errors) and `flutter test` green
      (460 tests).
- [x] 4.2 `openspec validate contact-about-visibility --strict` passes.
