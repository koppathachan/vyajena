# Design: classic-reactions

Built on `pet-reactions`, archived in the same pull request because its work was finished and
merged; this change then modifies the main spec.

```mermaid
flowchart LR
  W["ReactionPose on the wire"] --> K{In the set?}
  K -->|yes| A[Face of the reactor's pet]
  K -->|left the set, or newer| N[Kept, not shown]
```

## D1. Wire values
No released app has reactions, but two test phones hold some, and `buf breaking` forbids
removing a value. A value keeps its number and name while its meaning stays; every other pose
gets a new number, and no number changes meaning.

| Reaction | Value | |
|---|---|---|
| Thumbs up | `REACTION_POSE_THUMBS_UP` = 8 | new |
| Heart | `REACTION_POSE_LOVE` = 1 | kept |
| Laughing | `REACTION_POSE_HAHA` = 3 | kept |
| Surprised | `REACTION_POSE_SURPRISED` = 9 | new |
| Sad | `REACTION_POSE_AWW` = 4 | kept |
| Praying hands | `REACTION_POSE_PRAYING_HANDS` = 10 | new |
| Angry | `REACTION_POSE_ANGRY` = 11 | new |

`YAY` = 2, `HMM` = 5, `ARGH` = 6 and `ZZZ` = 7 are deprecated and never sent. Argh meant eyes
squeezed shut, which is not anger, so angry has its own number.

## D2. A stored pose that left the set shows nothing
It takes the path a pose from a later version already takes: kept, counted as that person's
one reaction, not drawn. Rejected: showing it as the nearest classic pose, which would put a
reaction in someone's mouth. Picking a new one replaces it as always. It needs no migration.

## D3. Close-up faces
A full-body pet spends about 12 of 32 pixels on the face, too few at 18 px. Reaction frames
are the face alone, with the sign over it: hands and heart in front, tears at the sides. The
raccoon's and axolotl's hands use the palette's warm yellow, because hands in their own colour
disappeared against the face, and the axolotl's heart uses its magenta. Palettes stay as they
are. The frames replace the `love` frame in the sheets and stay out of `PetAnimation`.

## D4. Names for screen readers only
The names are `Semantics` labels in the picker, on each group and on each row of the list.
Without the text line the picker's targets are padded to at least 48 px high.
