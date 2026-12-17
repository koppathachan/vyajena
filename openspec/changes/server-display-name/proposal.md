## Why

A user sees their server only as a `server_id` such as `chat.example.org`. One host
now runs several instances (#149, `server-instances`), so an operator wants each to
carry a human name, such as "Family" or "Book club". This was self-hostable task 5.1,
left open when that change was archived.

Status (owner, 2026-12-17): **ready to build.** It is small and touches no crypto.

## What Changes

- **Config:** an optional `display_name` per server instance (top level of its
  config), at most 40 characters, with no control characters.
- **Wire:** `ServerInfo.display_name` (field 7), the empty string when unset. It is
  additive, so there is no protocol version bump; old apps ignore it.
- **App:** the Profile tab shows the display name next to the `server_id`, and
  falls back to the `server_id` alone. The name is a label the server asserts. It
  never replaces the `server_id`, which stays the identity in every user id.
- **Deploy:** `deploy/server/instance.toml` gains a commented `display_name` line,
  and `provision.sh` takes an optional name.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `wire-transport`: Protocol version negotiation (`GetServerInfo` also returns the
  display name).
- `server-runtime`: Configuration (the optional `display_name` and its limits).
- `app-shell`: Profile tab (shows the display name next to the `server_id`).

## Impact

- `proto/vyajena/v1/devices.proto` (`ServerInfo.display_name = 7`), regenerated
  `pb.rs`.
- `server/src/runtime/config.rs` (field and validation), the `GetServerInfo`
  handler, and the effective-config startup log.
- `client/`: keep the name from `GetServerInfo`. `bridge/src/api/`: expose it, then
  regenerate the bindings. `app/lib/`: the Profile tab.
- `deploy/server/instance.toml` and `provision.sh`. `server/local.toml` gets an
  example comment.
- Out of scope: showing the name in onboarding, and a name inside the invite.
