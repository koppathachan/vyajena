# Design: double-tap-reaction

Built on `classic-reactions`. The app calls the same `onReact` callback the long-press row
calls, so sending, replacing, removing, showing at once and refusing stay in the core.

```mermaid
flowchart LR
  T[Tap on a message] --> C{Something under the finger takes taps?}
  C -->|yes| O[It gets the tap at once]
  C -->|no| S{Second tap within 300 ms, close by?}
  S -->|no| W[Remember it, do nothing]
  S -->|yes| R["Haptic, onReact(heart)"] --> K{Own reaction now}
  K -->|none| A[Heart added]
  K -->|heart| D[Heart removed]
  K -->|another| X[Heart replaces it]
```

## D1. One constant
`doubleTapReaction` in `reactions.dart` names the pose. Heart is recommended; the owner
decides.

## D2. Two single taps, not a double-tap recognizer
Flutter's `onDoubleTap` holds the gesture arena for 300 ms after the first tap, so every link,
picture and button inside the message would answer late. Instead the message listens for a plain
tap (`onTapUp`) and counts: a second one within `kDoubleTapTimeout` and `kDoubleTapSlop` of the
first is a double tap. The arena gives a tap to the innermost widget that wants it, on release
and without a wait, so a link or picture always wins over the message.

The cost: a double tap on a picture, video, card or link does not react, because its first tap
already acted. Rejected: delaying those taps, and reacting after the picture has opened, where a
double tap already means zoom.

## D3. Replacing and removing
`Client::react` already removes the pose the user has and replaces any other. The shortcut adds
no rule of its own. Rejected: ignoring the double tap when another pose is there, which would
make the same gesture do nothing for no visible reason.

## D4. Where it works
The shortcut is on when `onReact` is set, the condition that shows the row. System lines, report
blocks, game cards, deleted, unsupported and unaccepted messages have none. The tap counter
stays in the tree with no callback for them, so a message does not rebuild its picture when it
becomes accepted.

## D5. Feedback and accessibility
A light haptic on every double tap that reacts, replaces or removes. Nothing is animated, so
reduced motion needs no case. The counter is left out of the semantics tree: a screen reader
must not hear a tap action that does nothing alone, and it has the same poses in the row.
