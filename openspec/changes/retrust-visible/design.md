## Decisions
- The pending list is re-read on chat load, chat changes and the key-changed event, so it needs no prior event and survives restarts (it lives in the core).
- A DM shows its peer's banner only; the lobby and groups show every pending user.
- The banner's Re-trust calls `acknowledgeIdentityKey`, the same action as the notice card.
