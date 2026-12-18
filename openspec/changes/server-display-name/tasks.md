# Tasks: server-display-name

Ready to build (owner, 2026-12-17). Proto first.

## 1. Proto
- [x] 1.1 `devices.proto`: `string display_name = 7` on `ServerInfo`. Then run
  `buf lint`, `buf breaking` and `cargo run -p pbgen`.

## 2. Server
- [x] 2.1 `runtime/config.rs`: optional top-level `display_name`. Trim it, allow at
  most 40 characters and no control characters, and refuse to start when it is
  invalid.
- [x] 2.2 `GetServerInfo` returns the name, or `""` when unset. The effective-config
  startup log includes it.
- [x] 2.3 Tests:
  - `// spec: wire-transport/protocol-version-negotiation`
  - `// spec: server-runtime/configuration` (a valid name, too long, a control
    character)

## 3. Core, bridge, app
- [x] 3.1 Core: keep `display_name` from `GetServerInfo` with the other server info.
- [x] 3.2 Bridge: expose it, then regenerate:
  `cd app && flutter_rust_bridge_codegen generate`.
- [x] 3.3 App: the Profile tab shows "name (server_id)", or the `server_id` alone.
  Add a widget test tagged `// spec: app-shell/profile-tab`.

## 4. Deploy
- [x] 4.1 `deploy/server/instance.toml`: a commented `display_name` line.
  `provision.sh <name> <server_id> [admin] [display name]` fills it in.
- [x] 4.2 `server/tests/server/deploy_files.rs` covers the template line, and
  `shellcheck` passes.

## 5. Validation
- [x] 5.1 Run `cargo test --workspace`, clippy, `cargo fmt --check`,
  `cd app && flutter test`, and `openspec validate server-display-name --strict`.
