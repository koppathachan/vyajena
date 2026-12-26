## ADDED Requirements

### Requirement: No unencrypted copy is left behind
The app SHALL delete the file of a photo or video taken with its camera, or picked for a chat,
as soon as its bytes are read, whether the photo or video is then sent, cancelled or fails, and
also when reading or preparing it fails. It SHALL do the same with what the camera wrote when
the user backs out of it. Photos picked for several stickers MAY stay until their review
screen closes. When it starts it SHALL delete such files that an
earlier version or a crash left in its temporary folders, and no other file. It SHALL NOT
delete a file outside its own storage. The app enforces this.

#### Scenario: Backing out of the camera
- **WHEN** Bob records a clip and leaves the camera without using it
- **THEN** no file of the clip is in the app's storage

#### Scenario: Photo taken and cancelled
- **WHEN** Alice takes a photo in a chat and removes it from the tray without sending it
- **THEN** no file of the photo is in the app's storage

#### Scenario: Several stickers at once
- **WHEN** Alice picks five photos for stickers and closes the review screen, saving or not
- **THEN** no file of the photos is in the app's storage

#### Scenario: A clip that fails
- **WHEN** Bob records a clip and it cannot be prepared for sending
- **THEN** no file of the clip is in the app's storage

#### Scenario: Left by an earlier version
- **WHEN** Alice updates the app, whose temporary folder still holds photos she took, and
  starts it
- **THEN** those photos are gone from the folder

#### Scenario: On the Mac
- **WHEN** Alice picks a picture file on her Mac and sends it
- **THEN** her own file stays where it is

### Requirement: The time under a sticker
The time and the delivery tick under a sticker or a card, which have no bubble, SHALL be drawn
in a colour with a contrast of at least 4.5:1 against the chat's page, in every theme, light
and dark. The app enforces this.

#### Scenario: Own sticker in the light theme
- **WHEN** Alice sends a sticker with the light Arcade theme on
- **THEN** the time under it is dark on the light page

## MODIFIED Requirements

### Requirement: Save a photo or video
The app SHALL offer **Save to gallery** for a photo, sticker or video in a chat, in its
long-press sheet and in the full-screen viewer, whoever sent it, on iOS and Android. It SHALL
save a message's photo or video only when the user taps it. It SHALL ask for permission only then, and for no more than adding to the gallery. Media not
on the device SHALL be downloaded first. It SHALL confirm a saved photo or video, SHALL say
when permission is denied and offer the phone's settings, and SHALL say when saving failed.
A video sticker is saved as its first frame, so the entry and the confirmation SHALL say that
it is a still picture. Deleted media, expired media that is not on the device, and the Mac SHALL
have no such entry. The app enforces this.

#### Scenario: Save a photo Alice took
- **WHEN** Alice takes a photo in the app, sends it, opens it and taps "Save to gallery"
- **THEN** the phone asks once whether the app may add to her photos, the photo is in her
  gallery, and the app says "Saved to gallery"

#### Scenario: Denied
- **WHEN** Alice refuses the permission
- **THEN** nothing is saved, and the app says how to allow it, with a button to the settings

#### Scenario: Not downloaded yet
- **WHEN** Bob long-presses a video he has not opened and taps "Save to gallery"
- **THEN** the app downloads it and then saves it

#### Scenario: Video sticker
- **WHEN** Bob long-presses a video sticker
- **THEN** the entry says "Save as a still picture", and once saved the app says that a still
  picture is in the gallery

#### Scenario: Deleted
- **WHEN** Alice's photo was deleted
- **THEN** its tombstone offers neither Save nor Forward
