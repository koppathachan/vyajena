## Decisions

- A sticker's tap is removed rather than delayed: a tap on a picture must not wait
  for a second one (pet-reactions: Single taps are not delayed). This replaces the
  app-ui rule that a tap on any loaded image opens the viewer, for stickers only.
- Dolby Vision profiles 4, 7, 8 and 9 carry a base picture a plain decoder reads;
  profile 5 does not, and would decode in wrong colours, so it is refused.
