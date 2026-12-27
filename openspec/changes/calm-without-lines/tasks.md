# Tasks: calm-without-lines

## 1. Colours and shapes
- [x] 1.1 Calm's light and dark tokens from design D2, with the `calm` fills and the `lineless`
  getter; tests for every contrast in D2 and for the fills under simulated colour blindness.
- [x] 1.2 Theme: no lines, dividers or shadows; round shapes; the phone's font and the sizes in D7.
- [x] 1.3 The boxes that pass their own line colour (design D4), and the desktop panes.

## 2. Chat
- [x] 2.1 Others' messages without a bubble; own messages, mentions, quotes and the "New messages"
  words.
- [x] 2.2 Composer, field focus, failed sends and reactions.
- [x] 2.3 One avatar colour, presence dot and dash, tab bar, switches, button focus.

## 3. Stillness
- [x] 3.1 Calm sets reduced motion for the whole app; the connection icon follows it.
- [x] 3.2 A DM's row stays on the last message.
- [x] 3.3 A video sticker is still with a play mark. Starts after the media and sticker fixes merged.
- [x] 3.4 A tap plays it once, with its sound; under the phone's reduce-motion setting only the sound.
  A single tap does not wait for a second one, and a double tap still reacts.

## 4. Checks
- [x] 4.1 The Appearance screen's words and colour sample for Calm.
- [x] 4.2 Tests that Arcade and Bouncy Balls are unchanged; `flutter analyze` and `flutter test`.
- [ ] 4.3 Every tab, a chat, a sheet, a dialog, a menu and onboarding on a simulator, light and dark,
  at the largest text size too.
- [ ] 4.4 The owner's look at it on a phone.
- [x] 4.5 Green fills and accent, and the name `If you have ADHD` (design D1a); tests for the name
  and every contrast in D2.
