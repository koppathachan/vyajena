## 1. Phase 1 — show request + approval as QR (app-only)

- [ ] 1.1 On the new device's link screen, render the `vyajena-link:` request as a
  QR code alongside the existing text.
- [ ] 1.2 On the identity device's approve screen, render the `vyajena-approval:`
  approval as a QR code alongside the existing text.
- [ ] 1.3 Widget tests on the fake core tagged
  `// spec: app-ui/linking-shows-a-qr-code`: both screens show a QR encoding the
  same bytes as the text.

## 2. Phase 1 — scan to receive (app-only)

- [ ] 2.1 On the identity device's approve screen, offer a camera scanner that
  reads the request QR and feeds the same bytes to `approve_link`, with text paste
  retained as a fallback.
- [ ] 2.2 On the new device's link screen, offer a scanner that reads the approval
  QR and feeds it to `complete_link`, with text paste retained.
- [ ] 2.3 Request the camera permission only on the scan screens; handle a declined
  camera by falling back to paste.
- [ ] 2.4 Integration/widget tests tagged `// spec: app-ui/linking-scans-a-qr-code`
  and `// spec: app-ui/linking-falls-back-to-paste`. `cd app && flutter analyze` +
  `flutter test` green.

## 3. Phase 2 — relay rendezvous short-code (DEFERRED)

- [ ] 3.1 BLOCKED pending owner go-ahead for Phase 2. If taken: proto-first
  same-user-only rendezvous RPC + `protocol/` TTL/confirmation-code/alphabet
  bounds; server rendezvous store; core park/poll; app one-code flow with a shown
  confirmation code. Each with tests naming its requirement. Not started here.

## 4. Done (Phase 1)

- [ ] 4.1 `openspec validate easier-device-linking --strict` passes; `cd app &&
  flutter analyze` + `flutter test` green. (No Rust/proto change in Phase 1.)
