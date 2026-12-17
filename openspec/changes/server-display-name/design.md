## Context

`ServerInfo` already carries operator-set advisories (`latest_app_version`,
`min_app_version`) that the server fills from config and never acts on. A display
name has the same shape. Each instance has its own config
(`/etc/vyajena/<name>/config.toml`), so each can have its own name.

## Goals / Non-Goals

**Goals:** an optional, per-instance human name that the app shows.

**Non-Goals:**
- No name in the invite: the invite stays as short as it is.
- No onboarding change: `app-ui` operator-neutral onboarding is unchanged.
- No name in user ids.
- No change to trust or pinning.

## Decisions

- **D1: `ServerInfo`, not the invite.** The app already fetches `GetServerInfo`
  before it registers and on every connect, so it learns the name without making
  the invite longer. A name changed in config shows up on the next connect.
- **D2: A label, never an identity.**
  - The app always shows the `server_id` next to the name, as "Family
    (chat.example.org)". Without it, a server could name itself after another
    server and nothing on screen would show the difference.
  - The `server_id` stays the only thing that identifies a server.
- **D3: Limits.**
  - At most 40 characters, after trimming.
  - No control characters.
  - The server refuses to start with an invalid value, like any other config error.
  - An empty or missing value means "unset".
- **D4: No protocol version bump.** A new proto3 string field is additive, and old
  apps ignore it.

## Risks / Trade-offs

- [A misleading name] → the `server_id` is always shown beside it (D2).

## Migration Plan

1. Proto field and `pbgen`.
2. Server config, validation, `GetServerInfo` and the startup log.
3. Core, bridge (codegen) and the app's Profile tab.
4. Deploy template and `provision.sh`.

## Open Questions

None.
