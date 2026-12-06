## Why

Linking a second device is a two-way copy/paste of long opaque key blobs: the new
device shows a `vyajena-link:` request, the user carries it to the identity device
and pastes it, which shows a `vyajena-approval:` blob the user carries back and
pastes into the new device (device-identity: linking; app `link-a-device` /
`approve-link`). Shuttling two ~hundred-character strings between two phones is
error-prone and the main friction in onboarding a device — which is exactly the
moment that should feel seamless (owner, 2026-12-05: "let's also reduce linking
friction").

The linking payloads are already fine; only their *transport between the two
phones* is clumsy. `link_request` is already documented as something "to show as a
QR code or text" (client.rs), so the cheap win is already half-designed.

## What Changes

- **Phase 1 — QR, both directions (build-ready).** The new device SHALL show its
  link request as a QR code (encoding the same `vyajena-link:` bytes) as well as
  text; the identity device SHALL offer to scan it with the camera instead of
  pasting. The identity device SHALL show its approval as a QR (`vyajena-approval:`
  bytes); the new device SHALL offer to scan it. Text paste stays as a fallback.
  **No change to the linking payloads or protocol** — QR carries the same bytes, so
  no proto/core/server change; app-only.
- **Phase 2 — relay rendezvous short-code (deferred, designed only).** A smoother
  end state where the user types one short human code in one direction instead of
  scanning twice. Needs an ephemeral, same-user-only relay rendezvous endpoint and
  a confirmation code, so it is **proto-first** and specced later; captured here in
  `design.md` with its security requirements, tasks left blocked.

## Capabilities

### Modified Capabilities

- `app-ui`: linking and approving a device MAY be done by QR (show + scan) in both
  directions, with text paste as the fallback. (Phase 1.)

## Proto files touched

- **Phase 1:** none — QR encodes the existing linking bytes.
- **Phase 2 (deferred):** a same-user-only ephemeral rendezvous RPC in
  `proto/vyajena/v1/` plus `protocol/` TTL/confirmation-code bounds. Specified when
  Phase 2 is taken.

## Impact

- Phase 1: `app/` only — a QR generator on the showing screen and a camera scanner
  on the receiving screen for both the request and the approval; the camera
  permission; text paste retained. No core/server/proto change.
- Phase 2: `proto/`, `server/` (rendezvous), `client/`, `app/` — out of scope until
  taken.
