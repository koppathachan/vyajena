## Own profile row

Every own-profile setter (`pick_pet`, `set_pet_sharing`, `set_games_off`, the coarse
band) stores the row first and sends it after. `set_profile` did not: it relied on
`apply_own` when the server accepted the message. A pet change between the send
and the acceptance read the old row (no name) and sent it. Fix: `set_profile`
stores first too. Since every setter now does, the stored row is always at least
as new as any accepted own `Profile`, so `apply_own` applies one only when no row
is stored; otherwise an older acceptance would undo a newer change until the next
acceptance. Messages are accepted in send order, so peers end on the newest row.

## Sounds

`just_audio`'s default player activates the shared audio session on play: on
Android it requests audio focus (`AUDIOFOCUS_GAIN`), on iOS it plays in the default
`soloAmbient` category; both stop other apps' audio. The blip players are built
with `handleAudioSessionActivation: false` and `androidApplyAudioAttributes:
false`, with sonification attributes, so Android asks for no focus. On iOS the
category is per app: before a blip the app sets `ambient` + `mixWithOthers`
(still silenced by the ringer switch, as "Sounds respect the OS silent/ringer
state" requires) unless a hold is taken. The video viewer and the voice recorder
take a hold while they own the session, so a blip never changes their category.
A voice clip's playback sets the iOS default `soloAmbient` again before it plays,
so it still pauses other audio, as before.

## Removing a closed group

The server drops a named group's members when it is closed, so it cannot check
that the caller was a member, as it does for a DM (whose two users stay in its
kind). It accepts any closed named group: the call only adds an id to the caller's
own removed set, which only that user's devices see, so it reveals nothing and
affects no one else. The lobby, the channels group, game groups, open groups and
unknown ids are still refused. The client removes a closed named group's messages,
read mark and row, as for a DM.
