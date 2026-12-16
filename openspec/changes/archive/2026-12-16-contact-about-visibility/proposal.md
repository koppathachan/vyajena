## Why

Two owner asks about where a contact's `about`/status line is shown:

1. **Member profile omits the `about`.** Tapping a contact opens their profile
   (`app/lib/members/member_profile_screen.dart`), which shows the avatar, name,
   device count and badge — but not the member's `about`, even though the core
   already exposes it (`CoreService.profile(UserRef) -> ProfileInfo.about`, already
   loaded via `UserNames`). The one place dedicated to showing who a contact is
   doesn't show their status line.

2. **The list subtitle is cramped to one line.** In the Chats and Contacts lists
   the `about` (and the last-message preview) is shown inline beside the name on a
   single line (`InlineTitle`/`InlineAbout`, `maxLines: 1`), so a longer status is
   mostly ellipsised away. The owner wants the subtitle to be able to show on **two
   lines** (ellipsised) so more of it is visible.

## What Changes

- **Member profile shows the `about`.** The member profile presents the member's
  `about` text under the name/device-count when they have set one; nothing when
  they have not. Presentation only — the value already comes from the core.
- **List subtitle moves under the name.** The Chats-list and Contacts-tab subtitle
  moves from inline-beside-the-name to its own line **under** the name — the
  conventional chat-list layout. The name is one line, ellipsised; the subtitle
  below it may show up to two lines, ellipsised, so more of a contact's `about` is
  visible.

## Open decisions resolved / pending

- **5a (member profile `about`): no decision needed** — showing a value the core
  already provides on the screen meant to describe the contact.
- **5b (list subtitle placement): OWNER DECIDED (Akhil, 2026-12-08) — option (ii),
  two lines under the name.** The owner chose the conventional chat-list layout:
  the status/about on its own 1–2 line row under the name, ellipsised at two. This
  **intentionally supersedes** the inline-beside-name placement specced by the
  just-merged `chat-list-activity-order` / `contacts-inline-about-badges` (PR
  #100); the owner accepts that reversal. The tracker should retire the superseded
  single-line/inline-subtitle scenarios of those changes when it archives this one.

## Proto files touched

None. App-only presentation; no `.proto`, server or core change.

## Capabilities

### Modified Capabilities

- `app-shell`: the Member profile requirement gains the member's `about`; the Chats
  list and Contacts tab subtitle moves under the name (one-line name, up-to-two-line
  subtitle), superseding the inline-beside-name placement.

## Impact

- **App (`app/`):** `app/lib/members/member_profile_screen.dart` (show the
  `about`); `app/lib/shell/inline_title.dart` (`InlineTitle` stacks the subtitle
  under the name, `InlineAbout` wraps to two lines). The Chats-list and Contacts-tab
  screens need no change — they already pass their subtitle to `InlineTitle`; the
  Chats-list rotating DM subtitle keeps one line each side so its cross-fade does
  not change the row height. The `about` value is already loaded via `UserNames`;
  nothing logged, UI through the core.
- **Tests:** `app/test/members/` — the profile shows a member's `about` and shows
  none when unset; the Contacts row shows the `about` under the name (two lines).
  `app/test/chat/chat_list_redesign_test.dart` — the Chats-list subtitle sits under
  the name.
- **Deploy:** app-only; ships in the next app build. No migration, no server or
  relay change.
