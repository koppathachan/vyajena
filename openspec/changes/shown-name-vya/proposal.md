## Why

The owner wants people to see the app as **Vya**. Only the shown name changes: the
project, the code and the app id keep "vyajena", so an installed app updates in place and
keeps its account, keys and chats.

## What Changes

- The home screen, the share sheet, the permission questions, the Mac's menus and every
  text in the app say "Vya".
- The release check expects "Vya".
- The spec says what the app calls itself, and which names must never change.
- `app/store/listing.md` gets a **proposed** store text. The owner has not approved it.

## Capabilities

### Modified Capabilities

- `app-release`: what the app calls itself; which names stay.

## Impact

- `app/ios`, `app/android`, `app/macos`, `app/lib`, `app/store`, `tools/desktop`.
- No change to the server, the core, the wire contract or stored data.
- Not part of this: the website and its privacy policy, store submission, a version bump.
