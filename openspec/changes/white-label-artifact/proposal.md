## Why

**Parked (owner, 2026-12-17)** until a second operator wants to publish their own app.
Nothing here is built; the bundle id, branding and safety contact are still hard-coded.

To let operators **truly self-host** — their own server, relay, *and* their own
published app — the one thing that must stay fixed for two builds to interoperate is the
**protocol**. The build already externalizes push creds; the remaining per-publisher
bits (bundle id, branding) are still hardwired. This lifts them into a build-time
profile so the same source compiles to any publisher's artifact. A follow-on change
(not needed for the co-located friend test, which uses the owner's one app).

## What Changes

- A **build-time "artifact profile"** for the per-publisher bucket: `vyajena.appId`
  Gradle property (Android `namespace`/`applicationId`), an xcconfig bundle-id variable
  (iOS `Runner` + `NotificationService` extension + tests), a generated Dart
  branding / `--dart-define` (app name, display name, safety contact), and an assets dir
  (icon/branding).
- Push identity stays externalized as today (`~/.vyajena-push/`): Android
  `google-services.json`, iOS APNs `.p8`, server `credentials_dir` + `apns_team_id` +
  `apns_topic`.
- **Binding rule (startup check):** a server's `apns_topic` must equal its app's bundle
  id, and its Apple Team / Firebase project must match that app.
- **Fixed-for-compat invariant:** a white-label build may change **only** the artifact
  bucket; it compiles the unmodified `protocol/` + `proto/` contract (version negotiated
  per federation), and must not alter ceilings, group-context extension ids, signing
  labels, cert-check rules, or ciphersuite. *Change the artifact, never the protocol.*

No `.proto` change and no `protocol/` change — that is the whole point.

## Capabilities

### New Capabilities
- `white-label`: the build-time artifact profile (bundle id / branding / push identity),
  the `apns_topic == bundle id` binding rule, and the "change the artifact, never the
  protocol" compatibility invariant.

### Modified Capabilities

(The `apns_topic`/bundle-id binding check is new behavior captured under `white-label`;
`server-deployment` and the app build config are touched in implementation only, with no
existing requirement re-stated.)

## Impact

- `app/android/app/build.gradle.kts` (appId from a Gradle property), `app/ios/`
  (xcconfig bundle-id var across targets), `app/pubspec.yaml` + a generated Dart
  branding file, `app/assets/`, `app/lib/app/moderation.dart` (safety contact).
- `server/src/push/config.rs` (binding check). No `protocol/`, `proto/`, or core-crypto
  change.
- Explore basis: `docs/multi-tenant-exploration.md` §14 (OQ-G3) and
  the push designs D6/D8.
