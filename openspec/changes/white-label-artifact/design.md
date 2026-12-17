## Context

The build already externalizes push creds to `~/.vyajena-push/` (Android
`google-services.json` via Gradle prop `vyajena.googleServices`; iOS APNs `.p8`; server
`credentials_dir` + `apns_team_id`/`apns_topic`). Still hard-coded per publisher:
`com.purplechaamba.vyajena` (Android `build.gradle.kts`, iOS pbxproj across Runner +
NotificationService + tests), the app name (`pubspec`, `CFBundleDisplayName`), assets,
and `support@purplechaamba.com` (`moderation.dart`). Realizes exploration OQ-G3.

## Goals / Non-Goals

**Goals:**
- Lift bundle id + branding into a build-time artifact profile; same source → any
  publisher's build.
- A startup binding check: `apns_topic == bundle id`, creds match that app.
- Encode "change the artifact, never the protocol" as a compatibility requirement.

**Non-Goals:**
- No `protocol/`, `proto/`, or core-crypto change (that is the whole point).
- Not a store-submission pipeline or CI matrix for multiple publishers.
- Not operator-run app signing infrastructure.

## Decisions

- **D1 — Android app id from a Gradle property** (`vyajena.appId`), defaulting to the
  current value so existing builds are unchanged.
- **D2 — iOS bundle id from an xcconfig variable** applied to Runner, the
  NotificationService extension (bundle-id suffix), and the test targets, so all targets
  move together.
- **D3 — App name / display name / safety contact from a generated Dart config** (or
  `--dart-define`), replacing the literal in `moderation.dart` and pubspec/Info.plist.
- **D4 — Branding assets from a configurable assets dir**, defaulting to the current
  `assets/`.
- **D5 — Binding check in `server/src/push/config.rs`** at startup: `apns_topic` must
  equal the configured bundle id; warn or refuse per operator policy. Rationale: a
  mismatch makes push silently fail, which is hard to diagnose in the field.

## Risks / Trade-offs

- [Touching the live app's build files] → every default equals today's value, so the
  owner's build is unchanged unless a profile overrides it.
- [iOS has several targets carrying the bundle id] → one xcconfig variable drives all;
  verify the NotificationService suffix derives from it.
- [Operators must be their own Apple/Google publishers for a true white-label] →
  inherent (iOS has no shared-publisher escape); documented, not solved here.

## Migration Plan

1. Introduce the profile with defaults = current values (no behaviour change).
2. Parameterize Android/iOS/Dart/assets to read the profile.
3. Add the server binding check.
4. Document how an operator supplies a profile + their own push creds.

## Parked (2026-12-17)

Parked by the owner until a second publisher exists. No dependency on another change.

## Open Questions

None open. Resolved: the binding check warns and does not refuse, since a dev build may
run without push (the spec says so).
