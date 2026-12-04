## Why

The owner-approved redesign gives the Contacts tab the same one-line, name-plus-`about`
treatment as the Chats list, and restyles its member markers. Today the Contacts tab
(`app-shell`, as modified by `shell-nav-consistency`) lists members with just an
avatar and name plus an `admin` badge and a "you" marker; the member's `about` is not
shown on the row, and the markers' placement is unspecified. The owner wants each
contact to read as the person themselves — their `about` **inline** beside the name —
and the "YOU" / "ADMIN" markers given fixed, visually distinct positions on the
avatar.

This is **presentation-only** on the Contacts rows. The peer `about` already reaches
the app inside each member's `Profile`; nothing on the wire, the server or the core
changes.

## What Changes

- **`about` inline on each contact row.** The member's `about` is shown inline beside
  the name (muted, ellipsised — the same single-line treatment as the Chats list),
  and left **blank** when the member has set no `about`.
- **YOU / ADMIN markers positioned and distinct.** The current user is marked with a
  "YOU" tag at the avatar's **top-left**; the admin with an "ADMIN" tag at the
  avatar's **bottom-right**; the two are visually distinct from each other (the demo
  used a filled accent tag for YOU and a green tag for ADMIN — colours non-normative).
- **Device count stays off the row.** It lives on the member profile, where
  `shell-nav-consistency` already moved it — not on the Contacts row.
- **No proto / server / core change** — the row is composed in the app from the
  member `Profile` it already has.
- **Out of scope:** the Chats-list rows (covered by `chat-list-activity-order`); the
  member profile itself (`shell-nav-consistency`); any Invite / create-group /
  replace-user behaviour (unchanged).

## Open decisions (owner)

- None blocking. Marker colours and the exact tag styling are non-normative design
  tokens; the normative rule is "`about` inline (blank if none), a YOU tag top-left
  and an ADMIN tag bottom-right, visually distinct, no device count on the row".

## Proto files touched

- None. No `.proto`, `protocol/`, server or core change; the app re-composes the
  Contacts row from the member `Profile.about` the bridge already provides.

## Capabilities

### Modified Capabilities

- `app-shell`: the Contacts tab row shows the member's `about` inline beside the name
  (blank if none), with a YOU marker top-left and an ADMIN marker bottom-right on the
  avatar, and no device count on the row. (Modifies the existing **Contacts tab**
  requirement — the version already modified by `shell-nav-consistency`; `app-shell`
  is pending, so this is reconciled at archive — see `design.md`.)

## Impact

- **App (`app/`):** `members/contacts_tab.dart` (and the member row widget) shows the
  peer `about` inline (blank if none) and places the YOU / ADMIN tags on the avatar;
  reuses the single-line inline-subtitle treatment from `chat-list-activity-order`.
- **Depends on / references:** `app-shell` (the Contacts tab — **pending**),
  `shell-nav-consistency` (**landed**: tap opens the member profile, device count
  moved there), `message-content` (`Profile.about`), and `chat-list-activity-order`
  (the shared single-line inline treatment). The "Contacts tab" requirement is also
  touched by `app-shell` and `shell-nav-consistency`; all fold at archive (the
  tracker coordinates the cross-change collision).
