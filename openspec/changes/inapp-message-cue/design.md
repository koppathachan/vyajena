## Decisions

- The cue is decided in `NotificationService` from the core's message event and
  its notification summary, so muted and closed chats (left out of the summary)
  stay silent and the words are the notification's own.
- The open chat is tracked by the chat screen registering its id while mounted.
- A cued arrival is removed from the "recent arrivals" list, so the background
  announcement skips it; an uncued arrival keeps today's behaviour.
- The sound reuses the bundled `assets/sounds/recv.wav`; the sender name is an
  on-screen-only addition (decrypted names reach Dart only to be shown).
