## 1. Floor — newly linked device shows it has no earlier history (build-ready)

- [ ] 1.1 On a freshly linked device, show a notice on each conversation that
  messages from before the device was linked are not on it (reuse the chat's
  existing notice styling; app-only, no core/server change). Distinguish from the
  re-add "not kept" notice, which already exists.
- [ ] 1.2 Widget test on the fake core, tagged
  `// spec: app-ui/a-newly-linked-device-shows-it-has-no-earlier-history`: a
  freshly linked device shows the notice; the original device does not.
- [ ] 1.3 `cd app && flutter analyze` clean and `cd app && flutter test` green.

## 2. Backfill — deferred until the owner chooses an approach

- [ ] 2.1 BLOCKED on owner decision (proposal Open decisions 1–5). If approach B
  (peer-to-peer E2EE backfill) is chosen: add the proto message/RPC and
  `protocol/` bound (proto-first), then the core transfer and the app, each with
  tests naming its requirement. Not started until the approach and bounds are set.
