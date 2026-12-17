# Tasks — white-label-artifact

**Parked (owner, 2026-12-17)** until a second publisher exists.

App build config + one server startup check. No `protocol/`, `proto/`, or core-crypto
change. Verifiable here: builds + `shellcheck`; store submission is out of scope.

## 1. Android profile
- [ ] 1.1 `app/android/app/build.gradle.kts`: `applicationId`/`namespace` from a
  `vyajena.appId` Gradle property, default = current value.

## 2. iOS profile
- [ ] 2.1 An xcconfig bundle-id variable applied to `Runner`, `NotificationService`
  (suffix derived), and test targets; default = current value.

## 3. Dart / branding profile
- [ ] 3.1 App name, display name and safety contact from a generated Dart config or
  `--dart-define`; replace the literal in `app/lib/app/moderation.dart` and
  pubspec/Info.plist.
- [ ] 3.2 Configurable branding assets dir, default = `app/assets/`.

## 4. Server binding check
- [ ] 4.1 `server/src/push/config.rs`: at startup assert `apns_topic` == the configured
  bundle id and that creds match that app; warn, never refuse (spec).
- [ ] 4.2 Test `// spec: white-label/binding` (mismatch is reported).

## 5. Compatibility guard + docs
- [ ] 5.1 Document "change the artifact, never the protocol"; list the artifact bucket
  vs the fixed protocol surface.
- [ ] 5.2 Confirm a profile-only change still builds and is protocol-identical (no
  `protocol/`/`proto/` diff).

## 6. Validation
- [ ] 6.1 Default profile reproduces today's build (bundle id, name, assets unchanged).
- [ ] 6.2 `openspec validate white-label-artifact --strict` passes.
