## Why

The owner's device check of the 1.13 build found five app bugs: a game card above
an earlier picture, no iPhone badge for a game move, a win card dated "Yesterday",
a black line across the picture viewer, and a failed send that is unreadable and
looks undeletable.

## What Changes

- A game card is dated by the server's accept time and sits below messages its
  neighbours' senders stamped earlier.
- A game move refreshes the app-icon badge and the chat list's unread count.
- The picture viewer's bar draws no border across the picture.
- A failed send reads in plain words, in the bubble's own text colour, and a tap
  on it opens the sheet with Delete.

No wire, proto, core or bridge change.
