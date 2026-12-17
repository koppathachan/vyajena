## Context

Self-hostable D3 ruled this out for the MVP. The client keeps one server and one
identity. Multi-tenant instances (#149) make it more likely that one person is on
two servers run by the same host.

## Goals / Non-Goals

**Goals:** two or more servers in one install, each fully isolated on the device.

**Non-Goals:**
- No cross-server chat: that is `server-federation`.
- No shared identity key across servers.

## Decisions

- **D1: Isolation per server.** Each server gets its own identity key, its own store
  and its own keystore entries. Nothing is shared except the platform push token
  and app settings. One server's compromise or removal must not touch another's
  state.
- **D2: Today's install becomes the first namespace.** A one-time migration wraps
  it, and nothing is re-joined.

## Parked (2026-12-17)

Parked by the owner. To settle when it is unparked:

- The switcher's layout.
- How one notification names its server.
- Whether the lock screen or biometrics gate each server.
- The `logout()` and account-deletion surface per server.

## Risks / Trade-offs

- [A large core and app change] → isolation per server (D1) keeps the server and the
  protocol unchanged.

## Open Questions

None for the owner while parked.
