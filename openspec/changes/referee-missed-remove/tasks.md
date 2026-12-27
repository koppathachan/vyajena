# Tasks: referee-missed-remove

- [x] 1.1 The home queues its own proposals for its peers. Test
  `// spec: server-federation/the-homes-own-proposals-reach-its-peers` (order, reissue,
  dropped link).
- [x] 1.2 The core takes the home of a game group as its server. Fast test, same id.
- [x] 1.3 End to end: a device is revoked, then the referee follows a new game.
- [x] 1.4 A stuck peer member is added again: `PeerReaddRequest`, both sides. Test
  `// spec: server-federation/a-stuck-peer-member-is-added-again` (who may ask, once per
  epoch, resent until the Welcome).
- [x] 1.5 Acknowledgements in peer-homed groups. Test
  `// spec: server-federation/a-peer-homed-groups-envelopes-are-acknowledged`.
- [x] 1.6 End to end: a referee stalled under the old servers follows the next game after
  the update.
