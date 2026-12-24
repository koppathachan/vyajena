# Design: attach-grid-stickers

```mermaid
flowchart LR
  A[Attach] --> G[Grid] --> S[Stickers tray]
  S -->|tap one| Send[Sent]
  S -->|New| P[Photo picker]
  P -->|one photo| V[Preview: send or add]
  P -->|several| R[Review: cut one by one, untick]
  R -->|Save| L[(Library in the core)] --> S
```

## D1. "New" does not ask how many
The photo picker already lets the user take one or several. One photo goes to the preview,
several to the review screen. A question before the picker would add a tap each time.

## D2. One cutout at a time, and little kept
A raw cutout of a 2048 px photo is up to 16 MB, so fifty would not fit. Photos are cut one
at a time and each is read from its file only when its turn comes. The screen keeps a small
picture of each result, and the full cutouts only up to 64 MB in all. A cutout over that is
dropped and made again from its photo on save. Nothing is written to disk by the app, and
the core still does the encoding.

The picker is asked for at most 50 photos, because it prepares all of them before it hands
over the first.

## D3. What was saved comes from the core's answers
The core refuses a save at the cap and returns the existing id for a sticker it already has.
The app compares each returned id with the ids listed before the save to tell "saved" from
"already saved", so it needs no new call and holds no copy of the limits. After a refusal it
still tries the rest: a smaller sticker may fit under the byte cap, and a duplicate always
does. If anything was not saved the screen stays open and says so, with the unsaved ones
still ticked, so the user can make room and save again.

## D4. When cutting out is offered
The tray and the import sheet ask the platform first. iOS needs 17. On Android the answer is
now whether Google Play services has the segmentation module; if it does not, the check
starts the download and answers no, so "New" appears once it is there. The Mac has no
cutout. Without one, saved stickers can still be sent, saved from a chat, and added as whole
pictures from Manage.

## D5. Room for the later changes
The review screen saves through `StickerLibrary` one sticker at a time and the tray only
reads the library, so syncing or sharing a set can be added behind the same interface.

## D6. What was saved is said in the tray
After a save the tray opens again on the new stickers. A snack bar would be hidden behind it,
so the tray itself says how many were saved.
