## Context

`Devices.RevokeDevice` already exists end to end: the RPC, the server's
enforcement (revoked device fails auth and its stream is closed with
`PERMISSION_DENIED`), `client::Client::revoke_device`, and the bridge
`revoke_device(device: String)` exposed to Dart as `core.revokeDevice(String)`.
`device-identity: Device revocation` specifies it. The only missing piece is the
app: `core.revokeDevice()` has no caller in `app/lib`. The owner asked to view
and remove their own devices and chose an app-only MVP (owner, 2026-12-04):
short hex ids plus a "This device" marker, with device labels and last-active
deferred (those need proto + server + core work).

## Goals / Non-Goals

**Goals:**
- A "Your devices" screen, reached from the Profile tab's Settings, listing the
  caller's own devices and letting them revoke any device other than the one in
  use.
- No protocol/server/core change: reuse the existing `core.members()`,
  `core.deviceId()` and `core.revokeDevice()`.

**Non-Goals:**
- Device labels, last-active or any per-device metadata (deferred; would need
  proto/server/core).
- Revoking the device in use, or any "remove this phone" / sign-out flow.
- Showing or revoking other users' devices.

## Decisions

**D1 — Reuse `core.members()`, filter to the caller.** The core has no
"my devices" call, but `members()` returns every `MemberDevice{user, device}` in
the group. The screen filters to devices whose `user == core.user.value`
(comparing username + serverId) and renders each `device` hex. Alternative — a
new bridge `myDevices()` — was rejected: it is core work the MVP explicitly
excludes, and the filter is trivial and correct in the one-group model.

**D2 — The device in use is identified by `core.deviceId()` and is never
revocable.** The screen marks the device whose hex equals `core.deviceId()` as
"This device" and renders no Revoke control for it. This is a client-enforced
safety rule: because the one device in use can never be revoked from this screen,
the user can never remove their last device, so the admin single-device
key-loss lockout cannot be reached through this UI. (The server still enforces
"a device may only revoke another device of the same user".)

**D3 — Revoke confirms, then reloads from the core.** A Revoke tap opens a
confirmation dialog ("Revoke this device? It will be signed out and removed from
your group."). On confirm the screen calls `core.revokeDevice(hex)` and then
re-reads `core.members()` so the revoked device drops out; a failure is shown
with a snack bar via `errorText()`. Reloading from the core (rather than mutating
a local list) keeps the screen truthful if the revoke partly failed.

```mermaid
sequenceDiagram
    participant U as User
    participant S as YourDevicesScreen
    participant C as core
    U->>S: open Your devices
    S->>C: members() + deviceId() + user.value
    C-->>S: own devices (one marked "This device")
    U->>S: Revoke (other device) → confirm
    S->>C: revokeDevice(hex)
    C-->>S: ok / error
    S->>C: members() (reload)
    C-->>S: list without the revoked device
```

## Risks / Trade-offs

- **`members()` is the group's devices, not strictly "my account's devices".** In
  the current one-group-per-user model the caller's own devices are exactly the
  own-user rows, so the filter is complete. → If multi-group lands, revisit to
  union across groups; recorded here so the assumption is explicit.
- **A revoke the server rejects (e.g. offline) leaves the device listed.** → The
  reload is from the core after the call, and the error is surfaced in a snack
  bar, so the list never silently lies about what was removed.

## Open Questions

- None. Labels/last-active are deferred by owner decision, not open here.
