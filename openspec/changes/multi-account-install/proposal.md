## Why

One install holds one server and one identity (self-hostable design D3): the device
state keeps a single `relay_address`, `server_id` and `tls_pin`. A person invited to
two servers, such as two instances on one host or a friend's server, needs a second
phone today. This was self-hostable task 5.2, left open when that change was archived.

**Parked (owner, 2026-12-17).** There's no urgency: users on two servers will reach
each other through `server-federation`, which is also parked, without a second
account. This proposal records the shape so it can be picked up later.

## What Changes

- **Per-server device state:**
  - The core keeps one namespace per joined server: store, keystore entries,
    identity key, pins and queued sends.
  - Joining from a second invite adds a namespace and leaves the first untouched.
- **Server switcher:** the app lists joined servers and shows one at a time. Unread
  counts and notifications carry the server they belong to.
- **Push:** one platform token, registered with each server, and each wake names its
  server.
- **Leave one server:** log out or account deletion on one server leaves the others
  intact.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `client-runtime`: a new requirement for several servers in one install.

## Impact

- `client/`: store and keystore namespacing, a migration that wraps today's single
  server as the first namespace, one engine per server.
- `bridge/src/api/` and `app/lib/`: switcher, per-server notifications, onboarding
  "add another server".
- Push registration per server. No proto change is expected, and none to server
  trust or MLS.
- Relates to `server-display-name`: the switcher shows each server's name.
