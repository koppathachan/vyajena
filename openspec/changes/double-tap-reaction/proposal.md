## Why

Reacting takes a long press and a pick. The owner asked for a shortcut: "lets also add double
tapping a message with a thumbs up. or a 'love'" (2026-12-26).

## What Changes

- **Double tap reacts.** Double-tapping a message puts one reaction on it, drawn with your own
  pet: the heart (open decision below).
- **Again takes it off.** Double-tapping when you already have that reaction removes it. If you
  had another one, the heart replaces it, as picking it in the row does.
- **Same messages as the row.** It works exactly where the long-press sheet shows the reaction
  row: own messages, groups, channels and DMs included. Nothing happens anywhere else.
- **Single taps stay instant.** Links, pictures, videos, cards, mentions, quotes, play buttons
  and reaction chips keep their tap with no added wait. A double tap on one of them is not a
  reaction; on a picture you double-tap its edge, caption or time, or use the long press.
- **A light haptic** when it reacts or takes off. No animation.

No `.proto`, core, bridge, server, relay or notifier change.

## Open decision for the owner

Heart or thumbs up. Recommended: heart, which most chat apps use for a double tap. It is one
constant in the app.

## Capabilities

### Modified Capabilities
- `pet-reactions`: a double tap as a shortcut for one pose.

## Impact

`app/lib/chat/message_tile.dart`, `app/lib/chat/reactions.dart` and their widget tests.
