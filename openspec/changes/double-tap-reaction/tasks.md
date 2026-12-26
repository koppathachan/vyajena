# Tasks: double-tap-reaction

## 1. App
- [x] 1.1 `doubleTapReaction` and the tap counter in `app/lib/chat/reactions.dart`, used by
  `MessageTile`.
- [x] 1.2 Widget tests: adds, removes, replaces another pose, own message, messages that cannot
  take a reaction, two slow taps, no semantics action
  (`// spec: pet-reactions/double-tap-to-react`), and single taps on links and pictures firing
  at once (`// spec: pet-reactions/single-taps-are-not-delayed`).

## 2. Checks
- [x] 2.1 `flutter analyze`, `flutter test`, `openspec validate double-tap-reaction --strict`.
- [x] 2.2 Look at it on a simulator with a temporary server, before and after.
