## 1. Game push mute (E)

- [x] 1.1 `Store::is_chat_muted`; game push sync uses it; store test (spec: game-push/devices-register-sealed-to-the-referee)
- [x] 1.2 The mute job marks game push dirty; the engine re-checks after a job; referee e2e test that a DM mute reaches the referee (spec: game-push/devices-register-sealed-to-the-referee)

## 2. Update screen mid-session (F)

- [x] 2.1 Engine reports update required on a refused stream or step; e2e test of a restart with a higher minimum (spec: wire-transport/minimum-app-version-is-enforced)
- [x] 2.2 `MustUpdateCover` over the navigator; widget test with a chat open (spec: app-ui/update-nudge)

## 3. Migration and release notes (G, H)

- [x] 3.1 the owner's runbook: the old referee's closed DM in the migration steps

## 4. Failed registration (I)

- [x] 4.1 The outbox clears a group's sent registration when its `SealedToReferee` fails and marks game push dirty; referee e2e test (spec: game-push/devices-register-sealed-to-the-referee)
