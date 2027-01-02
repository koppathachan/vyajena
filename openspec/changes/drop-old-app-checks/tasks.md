## 1. Core

- [x] 1.1 A new lobby starts with its owner on the inviter list; one from before stays without. Tests: `invite-proof/the-lobby-names-who-may-invite`, `invite-proof/any-members-device-lets-in-an-invited-person`.
- [x] 1.2 `people_with_old_apps`, `ReturnSetting::needs_update`, `AppsTooOld` and `MemberAppTooOld` go; with an old leaf the commit is still refused. Tests: `group-membership/an-outdated-device-keeps-its-place`, `self-rejoin/return-setting`.
- [x] 1.3 The own leaf is current when it lists the newest marker. Test: `message-padding/the-own-leaf-lists-the-core-s-current-capabilities`.

## 2. Bridge and app

- [x] 2.1 The bridge loses one call, one field and two error kinds; regenerate the bindings.
- [x] 2.2 The "update first" texts and disabled controls go. Tests: `app-ui/return-setting-in-group-info`.
- [x] 2.3 The Server admins screen names who is not on the list and adds them. Test: `invite-proof/the-lobby-names-who-may-invite`.

## 3. Finish

- [x] 3.1 The audit's other safe items: channel games flag, `ALREADY_WAITING`, two unused calls. Tests: `channels/games-in-a-channel`.
- [x] 3.2 All checks of `CLAUDE.md` pass.
