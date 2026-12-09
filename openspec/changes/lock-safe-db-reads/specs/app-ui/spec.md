## MODIFIED Requirements

### Requirement: Data on the phone
The app SHALL keep the core's database in the app's private storage. On Android it
SHALL set `allowBackup="false"`; on iOS it SHALL exclude the database from iCloud
backup and protect the database file and its `-wal` with `NSFileProtectionComplete`.
The core keeps keys in the Android Keystore or the iOS Keychain (client-runtime:
Key storage). Because an `NSFileProtectionComplete` file becomes unreadable while
the device is locked, the core reads the database's pages without memory mapping
(client-runtime: Local message store), so a read attempted in the locked window
fails with a recoverable error and is retried rather than faulting. The WAL `-shm`
wal-index — a volatile index holding no message content — SHALL instead be
`NSFileProtectionCompleteUntilFirstUserAuthentication`, so its memory-mapped pages
can be read after the first unlock (including while later locked) and do not fault;
message content stays `NSFileProtectionComplete` in the database and `-wal`.

#### Scenario: Android backup
- **WHEN** Bob's Android phone backs up to Google Drive
- **THEN** the app's database and files are not in the backup

#### Scenario: iOS at-rest protection while locked
- **WHEN** Bob's iPhone is locked and the core's background work reads the database
- **THEN** the database and its `-wal` stay `NSFileProtectionComplete` (message
  content unreadable at rest while locked), only the content-free `-shm` index is
  readable, and a read of locked content fails softly instead of crashing the app

### Requirement: Stop the core when the phone locks
The app SHALL stop the core and give back any iOS background time as soon as the
system reports that its protected data has become unavailable (the device locked)
while the app is keeping the core running in the background to finish a send
(app-ui: Finish sends in the background), and SHALL NOT begin that background wait
while protected data is already unavailable. On iOS the app observes
`UIApplication.protectedDataWillBecomeUnavailableNotification` and reads
`UIApplication.isProtectedDataAvailable`; other platforms report protected data as
always available and never lock. This spares the core useless work while the device
is locked — the keys are `WhenUnlockedThisDeviceOnly`, so it can do no crypto
there — and spares it repeatedly reading its `NSFileProtectionComplete` database in
the locked window. Should such a read happen anyway, it fails softly rather than
faulting (client-runtime: Local message store), so stopping on lock is
defense-in-depth, not the sole guard against the crash. The app enforces this.

#### Scenario: Lock during a background send
- **WHEN** Bob sends a message that still shows ⏳, switches away so the core keeps
  running to finish it, and then locks the phone
- **THEN** the app stops the core and ends the iOS background time at once, and the
  message waits for the next time the app opens (unlocked)

#### Scenario: Already locked when backgrounded
- **WHEN** the app is backgrounded with a message still unsent while the phone is
  already locked
- **THEN** the app stops the core at once and does not start the finish-sends wait

#### Scenario: Not locked finishes the send as before
- **WHEN** Bob sends a ⏳ message and switches away without locking the phone, and
  the core is connected
- **THEN** the core keeps running, finishes the send, and the app stops it as the
  finish-sends-in-background behaviour already specifies
