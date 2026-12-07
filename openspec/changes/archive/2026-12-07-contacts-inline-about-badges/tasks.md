## 1. Proto / contract

- [x] 1.1 None — confirm no `.proto`, `protocol/`, server or core change; the member
  `Profile.about` already reaches the app.

## 2. App (UI)

- [x] 2.1 `members/contacts_tab.dart` (and the member row widget): show the member's
  `Profile.about` inline beside the name, muted and ellipsised (reuse the single-line
  inline treatment from `chat-list-activity-order`); blank when there is no `about`.
- [x] 2.2 Place the "YOU" tag at the avatar's top-left and the "ADMIN" tag at the
  avatar's bottom-right, visually distinct from each other.
- [x] 2.3 Ensure the row shows no device count (it stays on the member profile from
  `shell-nav-consistency`).

## 3. Tests

- [x] 3.1 App widget test: a member with an `about` shows it inline; a member with no
  `about` shows a blank subtitle (no device count, no placeholder)
  (`// spec: app-shell/contacts-tab`).
- [x] 3.2 App widget test: the current user's row shows a "YOU" tag top-left and the
  admin's row shows an "ADMIN" tag bottom-right (`// spec: app-shell/contacts-tab`).

## 4. Docs

- [x] 4.1 Note the Contacts-row inline `about` and the YOU/ADMIN placement where the
  Contacts tab is documented; record the archive-fold with `app-shell` /
  `shell-nav-consistency` (tracker coordinates the "Contacts tab" collision).

## 5. Owner demo feedback

- [x] 5.1 Smaller YOU / ADMIN tags; admin actions as a 2×2 square of tiles; widget
  test (`// spec: app-shell/contacts-tab`).
