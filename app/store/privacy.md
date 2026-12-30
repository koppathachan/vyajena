# Privacy answers: the one source

app-release: Privacy disclosures match the app (design D10). Play Data safety,
the App Store privacy answers ("nutrition label"), `ios/Runner/PrivacyInfo.xcprivacy`
and `docs/privacy-policy.md` all come from this file. A change that sends new
data off the phone updates this file, the policy and the manifest in the same
change.

The "developer" is the owner, who also runs the server (the server) the app talks
to, the game server with its referee (the headless service that keeps score and
sends game pushes), and the notifier (the one service that holds the APNs and FCM
keys and hands pushes to Apple and Google). Nothing goes to anyone else.

## What leaves the phone

| Data | Leaves the phone as | Goes to | Kept |
|---|---|---|---|
| Message text, group name, display names, "about" text | End-to-end encrypted (MLS, RFC 9420) ciphertext; the server cannot read it | The owner's server | Until every recipient device has it, at most 30 days |
| Username (chosen by the group's admin) | Readable | The owner's server | While the user is in the group |
| Who invited the user (a signed note that proves the invite was real) | Readable | The owner's server | While the user is in the group |
| Identity and device public keys, device certificates, KeyPackages | Readable (public keys) | The owner's server | While the user or device is in the group |
| IP address | The network connection itself | The owner's server | Not stored (only in a debug log when a TLS handshake fails, off by default) |
| Push token (FCM registration token on Android, APNs device token on iPhone) | Readable | The owner's server, which sends Google (FCM) or Apple (APNs), through the notifier, a wake-up whose only text is "New message": no sender, group or content | While the device is in the group; cleared when notifications are refused or the device is removed |
| Mute choices (which conversations are muted, and "mute all") | Readable (conversation ids and one flag) | The owner's server, so a muted conversation raises no wake-up | Until the user unmutes; not removed by account deletion today |
| Game moves (when games are on) | End-to-end encrypted (MLS) to the game's members, which include the referee; the chat server cannot read them | The referee, which reads them to keep score | The referee keeps the game group's history like any member device; finished-game results (username, score, win/loss/tie) and per-username tallies with no set limit, not removed by account deletion today |
| Game push registration: the same push token, the app id, a per-device game push key and its id, the "every move" / "my turn" setting and the mute bit for that game's chat | HPKE-sealed to the referee's key inside the end-to-end encrypted game group; only the referee can open it, not the chat server or other members | The referee, which pushes through the notifier | Until the device leaves the game group (games off, removed, account deleted), logs out, its token is reported invalid, or the referee stops being that group's referee; the group's mute bit stays until the referee forgets the group, and the setting (one value per username) with no set limit |
| Game push (your turn, a move, game over) | Sealed per device (ChaCha20-Poly1305 under that device's game push key), fixed size; Apple and Google see only the timing, an opaque key id and, on iPhone, the fixed text "Game update" | Sent by the referee, through the notifier, to Google (FCM) or Apple (APNs); only the device can open it | Not kept by the referee or the notifier; the notifier stores no token and logs only a short per-start fingerprint |
| A link the user puts in a new card | The author's device requests that page and its picture once, over HTTPS, with no cookie, account or identifier; the site sees the device's IP address | The website the user chose, never the developer | Nothing kept by the developer; the card itself is an end-to-end encrypted message. Readers' devices contact the site only if they tap to open the link |
| When each device last connected, and how many devices a user has | Plain; shown to the server's admins once a device has been away for a long time, never with the device's name | The owner's server | While the device is in the group |

The sealed game push holds only what happened, the game group and game ids, an
optional room name and the send time: never who moved, the board or the score.
The phone opens it on the device (the iOS notification extension, or the app on
Android) and connects to nothing because of it.

Nothing else: no contacts, location, photos, files, analytics, crash reports,
advertising ids or tracking. The only third-party SDK is Google's Firebase
Cloud Messaging on Android (no Analytics), which receives the wake-ups and game
pushes; Google and Apple act as service providers delivering them, and the
referee and the notifier are the developer's own services, so the token is not
"shared" in the stores' sense. All traffic
is TLS 1.3 to a server whose key the invite pins, except the one request for a
card's link, which the user starts by adding that link.

## Google Play: Data safety

- **Does your app collect or share any of the required user data types?** Yes.
- **Is all of the user data collected by your app encrypted in transit?** Yes.
- **Do you provide a way for users to request that their data is deleted?** Yes:
  **in-app** — Profile › "Delete account" deletes the account and the data the
  server holds for the user (account-deletion). It is immediate and irreversible
  (type-to-confirm the username): the server removes the user's devices, key
  packages, push tokens, queued messages and uploaded media and frees the
  username, keeping only a minimal removed marker; the device wipes its local
  account, chats, history and keys. Messages other members already received stay
  on their devices (the server holds no history and cannot reach other members'
  copies). The referee drops the device's game push registrations once its
  devices leave the game groups. Not removed today: the server's mute set for
  the username, and the referee's finished-game results and tallies for it
  (removed on request by email). The admin account is the one exception: it is reset only by the
  operator on the server host (`server admin-reset`), not from the app. The
  admin can also still remove any user on request.
- **Data types collected:**
  - *Personal info › User IDs* (the username): collected, not shared,
    processed ephemerally: no; required; purpose: App functionality.
  - *Device or other IDs* (device public keys and certificates; the FCM push
    token, also held by the referee for game pushes): collected,
    not shared; required; purpose: App functionality.
  - *App activity › Other user-generated content* (game moves, finished-game
    results and win/loss/tie tallies, which the developer's referee reads and
    keeps): collected, not shared, processed ephemerally: no; optional (the
    games switch); purpose: App functionality.
- **Messages:** not declared as collected. They leave the phone only end-to-end
  encrypted, and nobody but the sender and recipients can read them; Play's
  guidance excludes end-to-end encrypted data from "collected". Re-check that
  wording at submission.
- **Shared with third parties:** none.

## App Store: privacy answers

- **Do you or your third-party partners collect data from this app?** Yes.
- **Identifiers › User ID:** collected; linked to the user; not used for
  tracking; purpose: App Functionality.
- **Identifiers › Device ID** (device keys and certificates; the APNs push
  token, also held by the referee for game pushes): collected; linked to the
  user; not used for tracking; purpose: App Functionality.
- **User Content › Gameplay Content** (game moves, finished-game results and
  tallies the developer's referee reads and keeps): collected; linked to the
  user; not used for tracking; purpose: App Functionality.
- **User Content › Other User Content / Emails or Text Messages:** not collected
  (end-to-end encrypted; the developer cannot read it).
- **Tracking:** none. `NSPrivacyTracking = false`, no tracking domains.

## Privacy manifest (`PrivacyInfo.xcprivacy`)

- Collected types: `NSPrivacyCollectedDataTypeUserID`,
  `NSPrivacyCollectedDataTypeDeviceID`, `NSPrivacyCollectedDataTypeGameplayContent`
  (linked, not tracking, App Functionality).
- Required-reason APIs (design D9, spike S4), both from the core's SQLite:
  `NSPrivacyAccessedAPICategoryFileTimestamp` (`C617.1`, its own files) and
  `NSPrivacyAccessedAPICategoryDiskSpace` (`E174.1`, before writing files).
