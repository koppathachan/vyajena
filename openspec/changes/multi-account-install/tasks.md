# Tasks: multi-account-install

**Parked (owner, 2026-12-17).** Nothing is built. When this is unparked, settle the
design's "Parked" items, then expand these tasks.

## 1. Core
- [ ] 1.1 Give the store and keystore one namespace per server, and migrate today's
  single server into the first namespace.
- [ ] 1.2 Run one engine per joined server. A second invite adds a namespace.
- [ ] 1.3 Tests: `// spec: client-runtime/several-servers-in-one-install`.

## 2. Bridge and app
- [ ] 2.1 Bridge API for the list of servers and the active server, then regenerate
  the bindings.
- [ ] 2.2 App: switcher, notifications labelled with their server, "add another
  server".

## 3. Push
- [ ] 3.1 Register the one platform token with each server, and route each wake to
  its server's engine.

## 4. Validation
- [ ] 4.1 `cargo test --workspace`, `cd app && flutter test`, and
  `openspec validate multi-account-install --strict`.
