## ADDED Requirements

### Requirement: Save a photo or video
The app SHALL offer **Save to gallery** for a photo, sticker or video in a chat, in its
long-press sheet and in the full-screen viewer, whoever sent it, on iOS and Android. It SHALL
save a message's photo or video only when the user taps it. It SHALL ask for permission only then, and for no more than adding to the gallery. Media not
on the device SHALL be downloaded first. It SHALL confirm a saved photo or video, SHALL say
when permission is denied and offer the phone's settings, and SHALL say when saving failed.
Deleted media, expired media that is not on the device, and the Mac SHALL have no such entry.
The app enforces this.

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

#### Scenario: Deleted
- **WHEN** Alice's photo was deleted
- **THEN** its tombstone offers neither Save nor Forward

### Requirement: Save camera photos and videos
The app SHALL offer a setting in the profile, on iOS and Android, off until the user turns it
on and kept on this device only, that also saves to the phone's gallery each photo and video
taken with the chat's camera, when it is taken. The setting SHALL say that saved copies are
outside the encrypted app. Turning it on SHALL ask for the permission, and a refusal SHALL
leave it off. A failed save SHALL be said and SHALL NOT stop the photo or video from being
sent. While it is off, and for gallery picks and received media always, the app SHALL save
nothing by itself. The app enforces this.

#### Scenario: Off at first
- **WHEN** Alice takes and sends a photo and never touched the setting
- **THEN** her gallery has no copy and the phone asks for no permission to save

#### Scenario: On
- **WHEN** Alice turned the setting on and takes a photo in a chat
- **THEN** the photo is in her gallery, whether or not she sends it

#### Scenario: Refused
- **WHEN** Alice turns the setting on and refuses the permission
- **THEN** the setting stays off and the app says how to allow it

## MODIFIED Requirements

### Requirement: Forward a message
The app SHALL offer **Forward** in the long-press sheet of a text message, a photo, a sticker
and a video, whoever sent it, and in the full-screen viewer of a photo or video. Forward SHALL
open a picker of the user's other chats — the lobby, named groups and open DMs — and SHALL
exclude the chat the message is in and any closed group or DM. Choosing a chat SHALL send the
content into it as a new standalone message: text through the normal send path (`sendText` for
the lobby, `sendMessageIn` otherwise), a photo, sticker or video with its caption through the
core (client-runtime: Forward media). The new message SHALL carry neither the original's
mentions nor its reply quote, and the app SHALL confirm with a snackbar naming the
destination. The app SHALL NOT offer Forward on a voice message, a card, a deleted message or
expired media that is not on the device. The app enforces this.

#### Scenario: Forward text to another chat
- **WHEN** the user long-presses a text message "hello" in the lobby, taps Forward
  and chooses the DM with Bob
- **THEN** the text "hello" is sent into Bob's DM as a new message and a snackbar
  names the destination

#### Scenario: Forward a photo to another chat
- **WHEN** Alice opens a photo she sent in the lobby, taps Forward and chooses the DM with Bob
- **THEN** the photo is sent into Bob's DM as a new message, without taking it again, and a
  snackbar names the destination

#### Scenario: The picker excludes the current and closed chats
- **WHEN** the forward picker opens for a message in the lobby while a DM is closed
- **THEN** the lobby is not listed and the closed DM is not listed

#### Scenario: Forward drops mentions and the reply quote
- **WHEN** the user forwards a message that mentions someone and replies to another
- **THEN** the sent message is plain text with no mention highlight and no reply
  quote

### Requirement: UI goes through the core
The app SHALL reach the server only through the Rust core over `flutter_rust_bridge`;
Dart code SHALL open no network connection and SHALL hold no key. Decrypted text
SHALL reach Dart only to be shown, and the app SHALL never write it to a file, a
log or a crash report, or send it anywhere. Decrypted pictures and clips SHALL follow the same
rule, with one exception: when the user taps Save to gallery, the app hands that one picture
or clip to the phone's gallery (Save a photo or video). The app enforces this; the core keeps
the only copy of messages in its SQLite store.

#### Scenario: No socket in Dart
- **WHEN** the app's Dart code under `app/lib/` is checked
- **THEN** it imports no `dart:io` socket or HTTP client and no network package,
  and every server call goes through a bridge function

#### Scenario: Nothing logged
- **WHEN** Alice receives "hi" and the app writes its debug log
- **THEN** the log names the kind of event but not "hi"
