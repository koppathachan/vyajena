## ADDED Requirements

### Requirement: Save a sticker
The app SHALL let the user save a sticker to their library both from the make-a-
sticker cutout preview (an "Add to my stickers" action, app-ui: Create a sticker) and
from a received image in the chat (a long-press "Save to my stickers" on the image
bubble), in each case asking the core to copy the encoded bytes into the store
(sticker-library: Saved sticker library) through `StickerLibraryScope.of(context)` so
a widget test runs on a fake. The app SHALL confirm the save and, when the core
reports the library is full, SHALL tell the user and save nothing. The app enforces
going through the core.

#### Scenario: Save a cutout from the preview
- **WHEN** Alice makes a cutout and taps "Add to my stickers" on the preview
- **THEN** the app asks the core to save it, confirms it was added, and it appears in
  her sticker tray

#### Scenario: Save a received sticker
- **WHEN** Bob long-presses a transparent image Alice sent and taps "Save to my stickers"
- **THEN** the app asks the core to copy it into his library and confirms it was saved

### Requirement: Send a saved sticker
The app SHALL offer a Stickers entry in the composer's attachment sheet, alongside the
gallery Photo and Video entries, that opens a tray of the saved stickers (most-recent
first) wherever images are offered (the lobby, named groups and DMs); tapping one SHALL
send it into the current conversation through the core's `send_saved_sticker`
(sticker-library: A saved sticker is still an ordinary image), with no re-cutout, as an
ordinary `Image`. The app SHALL open the tray and send through
`StickerLibraryScope.of(context)`, never constructing the store directly, so widget
tests run on a fake. The app enforces going through the core.

#### Scenario: Send from the tray
- **WHEN** Alice opens the Stickers tray in a named group and taps a saved sticker
- **THEN** the app sends it through `send_saved_sticker` and it appears in the group as
  sending until accepted, the same as any image

#### Scenario: Empty tray
- **WHEN** Alice opens the Stickers tray with no saved stickers
- **THEN** the tray shows an empty state pointing her to make or save one, and sends
  nothing

### Requirement: Manage your stickers
The app SHALL provide a "Your stickers" management screen that lists the saved
stickers (most-recent first) and lets the user delete and reorder them through
`StickerLibraryScope.of(context)` (sticker-library: Saved sticker library), showing an
empty state when there are none and a clear full-library message when the core's cap is
reached. Deleting a sticker SHALL remove it from the library only and SHALL NOT affect
any message already sent. The app enforces going through the core.

#### Scenario: Delete a sticker
- **WHEN** Alice deletes a sticker on the manage screen
- **THEN** the app asks the core to remove it, it leaves the list and the tray, and the
  stickers she already sent are unchanged

#### Scenario: Reorder stickers
- **WHEN** Alice drags a sticker to the front of the list
- **THEN** the app asks the core to reorder and the tray shows it first afterwards

### Requirement: Import a sticker
The app SHALL let the user import a single image from the phone (the OS photo/file
picker) into the library — as-is or run through the on-device cutout (sticker-library:
Saved sticker library) — through `StickerLibraryScope.of(context)` and the platform,
never the wire. Importing a malformed or oversized image SHALL be reported and save
nothing. The app enforces going through the core and the OS, not the wire.

Export (handing a saved sticker to the OS share sheet / save-to-Photos) is **deferred
to a future change**: it needs a new `share_plus` platform dependency, and the owner
chose to ship this change import-only (owner, 2026-12-07; see `design.md` D4). No
export affordance appears in this change.

#### Scenario: Import an image as a sticker
- **WHEN** Alice imports a photo from her gallery and chooses to cut it out
- **THEN** the app runs the on-device cutout and asks the core to save the result to
  her library

#### Scenario: Import a malformed image
- **WHEN** Alice imports an image the core cannot use
- **THEN** the app reports it and saves nothing
