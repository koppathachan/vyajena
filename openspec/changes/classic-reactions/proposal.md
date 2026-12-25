## Why

After trying the pet reactions the owner said: "One major issue is that the reactions have
labels, it shouldn't lets use the classic reactions but our pet variations" (2026-12-25).
The poses reused the pet's mood art, so they needed names to be understood.

## What Changes

- **The classic set.** Thumbs up, heart, laughing, surprised, sad, praying hands and angry
  replace Love, Yay, Haha, Aww, Hmm, Argh and Zzz.
- **New art.** A close-up of each pet's face with the classic sign, readable at 18 px.
- **No labels.** The names under the poses and in the who-reacted list go; screen readers
  still get them.
- **Unchanged.** One reaction per person, the reactor's own pet, grouping, "+N", the outline
  on your own, quiet delivery and the encrypted size.

Touches `proto/vyajena/v1/content.proto` (new `ReactionPose` values). No server, relay,
notifier or store change.

## Decisions by the owner (2026-12-25)

- The classic reactions as pet variations, without labels.
- The seven above, picked from a picture of every species in every theme.

No open decision is left.

## Capabilities

### Modified Capabilities
- `pet-reactions`: the set of poses, their art, and names for screen readers only.

## Impact

`content.proto` and generated code; `client/src/pet` and the pet art; the bridge type; the
reaction widgets.
