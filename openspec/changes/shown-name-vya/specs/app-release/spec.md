## ADDED Requirements

### Requirement: The app is called Vya
Everywhere the app shows its own name to a person it SHALL say "Vya": the home screen and
app list, the operating system's share sheet, its permission questions, the Mac's menus,
menu bar item, Finder and Dock, the Android gallery folder for saved pictures and videos,
and every text on its own screens. A text of the app SHALL
NOT say "Vyajena". The release check enforces the name on Android and iOS; the app's tests
enforce the texts.

#### Scenario: Bob updates
- **WHEN** Bob updates from an app that called itself "Vyajena"
- **THEN** his home screen shows "Vya", in the same place, and he is still signed in with
  his chats

#### Scenario: Alice shares a picture
- **WHEN** Alice shares a picture from her gallery
- **THEN** the share sheet lists "Vya"

#### Scenario: Saving on Android before and after
- **WHEN** Bob saved a picture with an app called "Vyajena", updates, and saves another
- **THEN** the new one is in the gallery folder "Vya", and the older one stays where it was

### Requirement: Names that never change
The names that an installed app, a stored key or a sent text depends on SHALL keep
"vyajena", whatever the app is called: the app id `com.purplechaamba.vyajena`, the app
group, the keychain and Keystore names, the database file and data folders, the storage and
signing labels, the text prefixes `vyajena-invite:`, `vyajena-link:`, `vyajena-approval:`
and `[vyajena-report v1]`, the notification channel ids, the server's TLS name and the
proto package. The app and the core enforce this.

#### Scenario: An invite from before
- **WHEN** Alice sent Bob an invite from an app called "Vyajena" and Bob opens it in an app
  called "Vya"
- **THEN** he joins as usual

#### Scenario: Keys and chats after the update
- **WHEN** Alice's app updates to the one called "Vya"
- **THEN** it opens the same database with the same keys, and she sees her history
