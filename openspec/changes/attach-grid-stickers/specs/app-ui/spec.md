## MODIFIED Requirements

### Requirement: Create a sticker
The app SHALL offer a make-a-sticker flow wherever it offers images (the lobby, named
groups and DMs), from "New" in the sticker tray (`Send a saved sticker`), and only when the
device reports that it can cut a subject out: pick a photo, run the on-device native cutout through a
`SegmentationSource`, show a preview of the transparent result over a checkerboard so
the cutout is visible, and on send hand the RGBA cutout to the core, which encodes
and sends it as an image. The app SHALL NOT encode, encrypt or upload the sticker
itself — it goes through the core, like any image. Several photos picked at once SHALL go
to `Make several stickers at once` instead of the preview. When segmentation finds no subject
or the platform API is unavailable, the app SHALL tell the user and send nothing. A
received transparent image SHALL be rendered without an opaque bubble fill so its
transparency reads. The app enforces going through the core.

#### Scenario: Pick, preview, send
- **WHEN** Alice picks a photo, sees the cutout preview and taps send in a DM
- **THEN** the app hands the RGBA cutout to the core, shows the sticker as sending
  until accepted, and never encodes or uploads it itself

#### Scenario: No subject to cut out
- **WHEN** Alice picks a photo with no clear subject
- **THEN** the app tells her no subject was found and sends nothing

#### Scenario: Sticker shows transparent
- **WHEN** Bob receives a sticker
- **THEN** the image bubble renders it without an opaque fill so the transparent
  background reads

#### Scenario: The device cannot cut out
- **WHEN** Alice opens the sticker tray on a phone or a Mac that cannot cut a subject out
- **THEN** no "New" is offered, so she never picks a photo that then fails

### Requirement: Send a saved sticker
The app SHALL offer one Stickers entry, and no other sticker entry, in the composer's
attachment sheet, alongside the gallery Photo and Video entries, that opens a tray of the saved stickers (most-recent
first) wherever images are offered (the lobby, named groups and DMs); tapping one SHALL
send it into the current conversation through the core's `send_saved_sticker`
(sticker-library: A saved sticker is still an ordinary image), with no re-cutout, as an
ordinary `Image`. The tray SHALL show "New" above the stickers where the device can cut a
subject out (`Create a sticker`). The app SHALL open the tray and send through
`StickerLibraryScope.of(context)`, never constructing the store directly, so widget
tests run on a fake. The app enforces going through the core.

#### Scenario: Send from the tray
- **WHEN** Alice opens the Stickers tray in a named group and taps a saved sticker
- **THEN** the app sends it through `send_saved_sticker` and it appears in the group as
  sending until accepted, the same as any image

#### Scenario: Empty tray
- **WHEN** Alice opens the Stickers tray with no saved stickers
- **THEN** the tray says she has none yet and that "New", right there, makes them from her
  photos, and sends nothing

#### Scenario: Empty tray without a cutout
- **WHEN** Alice opens an empty Stickers tray on her Mac
- **THEN** the tray says to save one from a chat or add a picture under Manage

### Requirement: Import a sticker
The app SHALL let the user import a single image from the phone (the OS photo/file
picker) into the library — as-is or run through the on-device cutout (sticker-library:
Saved sticker library) — through `StickerLibraryScope.of(context)` and the platform,
never the wire. The app SHALL offer the cutout only when the device reports that it can cut
a subject out, and otherwise SHALL go straight to the picker. Importing a malformed or oversized image SHALL be reported and save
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

#### Scenario: Import on the Mac
- **WHEN** Alice imports a picture on her Mac
- **THEN** the picker opens at once and the whole image is saved, with no cutout offered

## ADDED Requirements

### Requirement: Make several stickers at once
When the user picks several photos from "New" in the sticker tray, the app SHALL open a
review screen that cuts them out on the device one at a time, shows each result as it comes
and how many are done, and lets the user untick any before saving the ticked ones to the
library in one tap. It SHALL ask the picker for at most 50 photos, and SHALL NOT hold more
than 64 MB of full-size cutouts. A photo with no subject, or one that fails, SHALL be marked
and SHALL NOT stop the others. The user SHALL be able to stop the cutting and keep what is
done, or leave and save nothing. A sticker the library already has SHALL NOT be added again.
After saving, the app SHALL say how many were saved, how many were already there and how many
were not saved and why; when any was not saved the screen SHALL stay open with those still
ticked. The app enforces going through the core; the core enforces the library cap.

#### Scenario: Several photos, one bad
- **WHEN** Alice picks four photos and the second has no subject
- **THEN** three stickers appear ticked one after another, the second photo is marked "No
  subject", and "Save 3" is offered

#### Scenario: Untick, then save
- **WHEN** Alice unticks one of three results and taps "Save 2"
- **THEN** the app asks the core to save two and opens the tray with them in front, which
  says "Saved 2 stickers."

#### Scenario: Stop halfway
- **WHEN** Alice taps Stop after three of ten photos are done
- **THEN** no further photo is cut, and the three can still be saved

#### Scenario: Leave without saving
- **WHEN** Alice closes the review screen before saving
- **THEN** cutting stops and her library is unchanged

#### Scenario: The library fills up
- **WHEN** Alice saves five stickers and the core reports the library is full after two
- **THEN** the screen says two were saved and three were not because the library is full, keeps
  those three ticked, and lets her make room and save again

#### Scenario: Already saved
- **WHEN** Alice saves three stickers and one is already in her library
- **THEN** the app says two were saved and one was already there, and the library has it once
