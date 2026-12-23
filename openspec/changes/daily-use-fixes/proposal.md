# Proposal: daily-use-fixes

## Why

Three problems the owner hit in daily use of 1.15.1 (2026-12-23):

- The pet turns hungry after a few quiet hours, even after a whole day of chatting.
- Messages sometimes stay pending, then go out while incoming ones arrive together.
- The Profile tab is crowded by the theme and mode selectors.

## What Changes

- The pet's bucket halves every 24 hours instead of losing a fixed amount, with new
  numbers. Messages from the user's other devices feed it as of when they were sent.
- The pet weakens after 3 days away, is critical after 4 and dies after 5 (was 4, 6 and 7).
- The core checks its connection when the phone's network changes and sends its own
  HTTP/2 keepalives, so a dead connection is replaced in seconds, not up to 90.
- Waiting messages go out before the roles request on every connect, and the client's
  socket sends small writes at once (`TCP_NODELAY`), as the server's already does.
- Theme and Auto/Light/Dark move to an Appearance screen behind one Profile row.

## Impact

- No `.proto`, server or relay change. One device-store migration (0038).
- Open decision: the pet numbers in design D1 replace owner-approved ones and need the
  owner's yes before the merge.
