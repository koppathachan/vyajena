## 1. The shown name

- [x] 1.1 iOS, Android and macOS show "Vya". Test: `app-release/the-app-is-called-vya`.
- [x] 1.2 The texts in `app/lib/` and in the share extension say "Vya". Test: `app-release/the-app-is-called-vya`.
- [x] 1.3 `app/store/release-check.sh` expects "Vya".
- [x] 1.4 The names inside are pinned. Test: `app-release/names-that-never-change`.
- [x] 1.5 Android saves into the gallery folder "Vya". Test: `app-release/the-app-is-called-vya`.

## 2. Store text

- [x] 2.1 `app/store/listing.md`: the new store text, approved by the owner.

## 3. Checks

- [x] 3.1 Update over 1.21.0 on an iOS simulator: account and chats are there, the label and the share sheet say "Vya", an old invite opens.
- [x] 3.2 The same on an Android emulator.
- [x] 3.3 All checks of `CLAUDE.md` pass.
