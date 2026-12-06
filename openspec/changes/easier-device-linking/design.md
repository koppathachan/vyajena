## Context

Linking today (device-identity): the new device calls `link_request()` → shows
`vyajena-link:<b64url>`; the identity device calls `approve_link(request)` →
uploads a signed certificate via `Devices.LinkDevice` and shows
`vyajena-approval:<b64url>`; the new device calls `complete_link(approval)` →
authenticates, pins the user identity key, uploads KeyPackages, and is then Added
to the groups. The two blobs are the only things that must travel between the
phones, and they travel by copy/paste today. The approval blob is also a read-only
field that is awkward to copy (it is `SelectableText`, and FLAG_SECURE hides it
from screenshots on Android).

## Goals / Non-Goals

**Goals:**
- Remove the copy/paste friction without touching the linking crypto or protocol.
- Phase 1 ships now, app-only. Phase 2 is designed but deferred (needs server).

**Non-Goals:**
- Changing the linking payloads, certificate flow, or `max_past_epochs`/group Add.
- Doing history backfill (that is `device-history-sync`) — though QR linking and
  the link-time history choice meet on the same screens.

## Decisions

**Phase 1 — QR both directions (build-ready).** The request and the approval are
each shown as a QR encoding the exact same bytes used today, plus the existing text
for fallback. The receiving device scans with the camera. Two scans, no typing, no
protocol change. This is the cheapest meaningful win and is already anticipated by
`link_request`'s "QR code or text" contract.

**Phase 2 — relay rendezvous short-code (deferred).** The smoother end state: the
new device parks its request at the relay under a short human code (e.g. 6–8
characters); the identity device user types that code, fetches the request,
approves, and parks the approval back under the same code; the new device polls and
completes. One short code typed in one direction, nothing shuttled back.

Phase 2 security requirements (why it is proto-first and not shipped now):
- **Same-user only.** The rendezvous SHALL only ever pair devices of the *same*
  user; it never bridges two different users.
- **Confirmation code.** A short confirmation string derived from both devices'
  keys SHALL be shown on both so the user can confirm they paired the intended
  device, defeating a code-guess/hijack of the rendezvous slot.
- **Short TTL + single use.** A rendezvous slot SHALL expire quickly and be usable
  once, so a leaked code is useless after the window.
- **No secrets at rest in the clear.** The rendezvous stores only the already-opaque
  linking blobs, briefly; it never sees linking plaintext beyond what the blobs
  already are.

```mermaid
flowchart LR
    subgraph P1[Phase 1 - QR, build-ready]
      A[New device shows request QR] --> B[Identity device scans]
      B --> C[Identity device shows approval QR]
      C --> D[New device scans -> complete_link]
    end
    subgraph P2[Phase 2 - rendezvous short-code, deferred]
      E[New device parks request under short code] --> F[Identity device types code, approves, parks approval]
      F --> G[New device polls, completes]
      G --> H[Both show a confirmation code to match]
    end
```

## Risks / Trade-offs

- **Camera permission (Phase 1).** → Request it only on the scan screens; keep text
  paste as the fallback for users who decline the camera.
- **QR capacity.** → The blobs are a few hundred bytes of base64url, well within QR
  capacity at a readable density; no change needed.
- **Phase 2 rendezvous is new server attack surface.** → Hence deferred and
  proto-first, with the same-user, confirmation-code, TTL and single-use
  requirements above specced before any code.

## Open Questions

- **Phase 2 code length / alphabet** vs the confirmation-code strength — set as
  `protocol/` bounds when Phase 2 is taken.
- Whether Phase 1's two scans can be collapsed to one by also parking the approval
  locally over the same camera channel — likely not without the rendezvous, so it
  waits for Phase 2.
