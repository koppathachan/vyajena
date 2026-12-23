## MODIFIED Requirements

### Requirement: Vyajena is a share target
The app SHALL register as an operating-system share target for plain text and
images so other apps' share sheets list Vyajena. When the user shares such content
to Vyajena, the app SHALL open the chat picker and, on a chosen chat, compose the
content there: shared text SHALL be sent as a text message, and a shared image
SHALL be sent through the normal image send path as a new attachment. When the shared
text is a single `https://` link, or a title followed by one, and the chosen chat is a
channel, the app SHALL open the New card screen with that link instead of sending, with a
choice to send it as plain text. The share
entry point SHALL hand only the raw shared content to the app; all encryption and
sending SHALL happen in the app through the core, so no key, ciphertext or
decrypted message crosses the share boundary. If no user is registered on the
device yet, the app SHALL ignore the share with a brief notice rather than compose.
On iOS a share
extension SHALL be built and signed with the app. It SHALL take a web link, with the text
beside it as its title, else text, else one picture, and SHALL hold no key. When iOS does not
bring the app to the front, the extension SHALL say to open Vyajena, and the item SHALL wait there.
A waiting item SHALL be unreadable while the phone is locked, SHALL be left out of backups, and
SHALL be deleted once taken or replaced; one more than an hour old SHALL be deleted when the app
opens, without being offered. A share that launches the app SHALL wait until the app has opened its
data. The app enforces this.

#### Scenario: Share text from another app
- **WHEN** another app shares the text "look at this" to Vyajena and the user picks
  the lobby
- **THEN** the lobby receives "look at this" as a new text message

#### Scenario: Share a photo from the gallery
- **WHEN** the gallery shares one photo to Vyajena and the user picks a DM
- **THEN** the DM receives the photo as a new image message through the normal
  image send path

#### Scenario: Shared content never carries crypto
- **WHEN** content is shared to Vyajena
- **THEN** the share entry point passes only the raw text or image to the app, and
  the app's own core call does the encryption and sending

#### Scenario: Share before onboarding
- **WHEN** content is shared to Vyajena but no user is registered on the device
- **THEN** the app shows a brief notice and does not open the picker or send

#### Scenario: Share a song to a channel
- **WHEN** a music app shares a song link to Vyajena and Alice picks `music`
- **THEN** the New card screen opens with the link, and nothing is sent until she taps Post

#### Scenario: Share a song on an iPhone
- **WHEN** Alice shares a song from a music app on her iPhone and picks Vyajena
- **THEN** Vyajena opens on the chat picker, and for a channel the New card screen has the link

#### Scenario: Share while Vyajena is closed
- **WHEN** Alice shares a link and Vyajena was not running
- **THEN** the chat picker opens once the app has started

#### Scenario: iOS does not switch apps
- **WHEN** the extension cannot open Vyajena
- **THEN** it says to open Vyajena, and the chat picker opens when she does

#### Scenario: A forgotten share
- **WHEN** Alice opens Vyajena two hours after a share that never opened it
- **THEN** the item is deleted and no picker opens
