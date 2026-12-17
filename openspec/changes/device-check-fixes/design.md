# Design

## D1 — Badge on a game move
A move emits `GameChanged`, never `Message` or `ChatsChanged`. The notification
service and the chat list only reacted to those two, so the unread the core
counts for a game (one while it is the user's turn) never reached the badge or
the list. Both now also react to `GameChanged`. Moves stay silent on the wire: an
offline iPhone still learns of one at its next catch-up.

## D2 — Game card time
The card's day and clock come from the server's accept time (the clock that also
orders it), falling back to the sender's. A sender's skewed clock can no longer
date a result card "Yesterday". Ordering stays `server_seq`; only a game card is
moved down past the messages right after it whose sender-stamped time is earlier.

## D3 — Failed send
The reason maps rejection names to plain text; unknown reasons show as given.
The status uses the bubble's text colour (the error red is unreadable on the
fills). A tap on a failed bubble opens the long-press sheet, whose Delete already
clears an unsent own message (core `delete_message`, no new API).

## D4 — Viewer seam
The theme's `AppBarTheme.shape` is a sketched bottom border; the viewer's bar
overrides it with a plain shape.
