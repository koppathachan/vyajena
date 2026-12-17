## D1: Client-side only

The profile is encrypted; the server never sees the band or the flag, so there is
nothing to enforce there. A receiver stores the band only while the sender's
`pet_share` is true, so old rows and older clients show no band.

## D2: Presence matters

`pet_share` is `optional`: absent keeps the stored choice, `false` withdraws. An
unspecified band cannot signal withdrawal, so the flag is separate.

## D3: What turning it off can and cannot do

Members' stores may still hold ciphertext of earlier bands. Off means receivers
stop showing and drop the stored band; it cannot recall what was sent.

## D4: Species and name stay visible when off

The owner's choice: only mood, animation and the dead state are opt-in.

## D5: Sounds

Both iPhone sounds were square blips from one synth around 135 to 390 Hz, below
what the phone speaker reproduces, so they differed mainly in loudness. Send is a
short soft rising blip near 1.0 to 1.5 kHz; receive a two-note descending chime
near 880 and 660 Hz, louder. The Android channel id changes because a channel's
sound cannot change after creation.
