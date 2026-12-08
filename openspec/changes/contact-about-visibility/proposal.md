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
- **List subtitle may wrap to two lines.** The Chats-list and Contacts-tab inline
  subtitle may show on up to two lines, ellipsised, instead of one — so more of a
  contact's `about` (and a preview) is visible.

## Open decisions resolved / pending

- **5a (member profile `about`): no decision needed** — showing a value the core
  already provides on the screen meant to describe the contact.
- **5b (two-line list subtitle): OWNER DECISION PENDING.** The single-line inline
  subtitle is exactly what the just-merged `chat-list-activity-order` /
  `contacts-inline-about-badges` specced (name + `about` on one line). Two lines
  reverses that choice. The owner needs to pick the shape before 5b is finalised:
  (i) keep the inline-beside-name layout but let the subtitle wrap to two lines, or
  (ii) move the subtitle to a conventional two-line line under the name. This
  proposal/design is written for 5a; the 5b spec delta is added once the owner
  decides (flagged to the tracker 2026-12-08). Until then only the 5a delta below
  is active.

## Proto files touched

None. App-only presentation; no `.proto`, server or core change.

## Capabilities

### Modified Capabilities

- `app-shell`: the Member profile requirement gains the member's `about`; (pending)
  the Chats list and Contacts tab inline subtitle may wrap to two lines.

## Impact

- **App (`app/`):** `app/lib/members/member_profile_screen.dart` (show the
  `about`), and — once 5b is decided — `app/lib/shell/inline_title.dart` /
  `app/lib/members/contacts_tab.dart` / `app/lib/chat/chat_list_screen.dart` for the
  two-line subtitle. The `about` value is already loaded via `UserNames`; nothing
  logged, UI through the core.
- **Tests:** `app/test/members/` — the profile shows a member's `about` and shows
  none when unset.
- **Deploy:** app-only; ships in the next app build. No migration, no server or
  relay change.
