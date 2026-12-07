# test-build-speed Specification

## Purpose
TBD - created by archiving change faster-tests. Update Purpose after archive.
## Requirements
### Requirement: Dev profile links fast with line-table debuginfo
The dev build profile SHALL set `debug = "line-tables-only"` in the workspace
`Cargo.toml`, so test binaries link quickly while panics and backtraces keep
`file:line`; the per-package `opt-level = 3` overrides for the crypto and codec
crates (rsa, num-bigint-dig, image\*, opus-pure) SHALL be kept. `Cargo.toml`
enforces it and every `cargo build`/`cargo test` (local and CI) inherits it.

#### Scenario: A failing test still names the line
- **WHEN** a developer runs `cargo test -p client` and a test panics
- **THEN** the panic message still shows the source `file:line`, and with
  `RUST_BACKTRACE=1` the backtrace shows function names and lines

#### Scenario: Test binaries are smaller
- **WHEN** a developer builds the client test binaries with the dev profile
- **THEN** each links materially smaller than a full-`debug = 2` build (the
  investigation measured ~56 MB per binary at `debug = 2`)

### Requirement: One integration-test binary per crate
Each crate's integration tests SHALL compile into a single test binary per
crate — the files under `client/tests/`, `server/tests/`, `protocol/tests/` and
`bridge/tests/` are modules of one `tests/<crate>.rs` harness — so that editing
a workspace library re-links one binary per dependent crate rather than one per
file. The `// spec: <capability>/<title-slug>` tag on each test SHALL be
preserved on its function in the module. Because a crate-root test file resolves
`mod x` in its own directory, the harness `tests/<crate>.rs` SHALL declare each
module with `#[path = "<crate>/<area>.rs"]`. The bridge host peers `app_peer`,
`app_peer_images` and `app_peer_closed_dm` SHALL remain separate `#[ignore]`d
binaries, because `app/integration_test/run.sh` builds them by name with `cargo
test -p bridge --test <name> --no-run`. Tests that install a process-global
tracing subscriber (`tracing::subscriber::set_global_default`, which may run only
once per process) SHALL likewise remain separate per-file binaries — in `server`
these are `invite_logs`, `private_logs`, `push_end_to_end` and `push_provider` —
so they do not collide when co-resident. Cargo enforces the binary-per-crate
layout; `run.sh`/`--test <peer>` and the separate log-capture files enforce the
exceptions.

#### Scenario: A core edit re-links few binaries
- **WHEN** a developer edits `client/src/engine/mod.rs` and runs `cargo test
  -p client --no-run`
- **THEN** cargo re-links the single `client` test binary (plus the host peers
  it does not own), not the former ~50 per-file binaries

#### Scenario: run.sh still finds the host peer
- **WHEN** `app/integration_test/run.sh <device> chat` runs `cargo test -p
  bridge --test app_peer --no-run --message-format=json`
- **THEN** it resolves the `app_peer` executable exactly as before, because
  `app_peer` is still its own `#[ignore]`d binary

#### Scenario: A spec tag is still greppable
- **WHEN** a reviewer greps for `// spec: group-membership/commit-authority`
- **THEN** it is found on the corresponding test function inside the
  consolidated `client` harness

### Requirement: New worktrees build into the shared cargo target
A new git worktree SHALL build into the shared external-disk cargo target, not a
per-worktree `./target`, so it reuses the cached third-party builds and does not
duplicate ~20 GB or build cold (~20 min). Because `.cargo/config.toml` is
git-ignored and `git worktree add` does not copy it, a `make worktree
NAME=<name>` target SHALL create the worktree off `origin/main` and copy
`.cargo/config.toml` into it, and the README/CLAUDE "Working with other
sessions" note SHALL tell every session to do so. The `make worktree` target and
the documented step enforce it.

#### Scenario: make worktree points at the shared target
- **WHEN** a developer runs `make worktree NAME=device-test`
- **THEN** `../vyajena2-wt/device-test/.cargo/config.toml` exists and
  `cargo metadata` run there reports the shared `target_directory`, so the
  first build reuses the shared cache instead of compiling cold

#### Scenario: A bare worktree is caught by the note
- **WHEN** a developer instead runs a bare `git worktree add` and starts a
  build
- **THEN** the README/CLAUDE worktree note has already instructed copying
  `.cargo/config.toml` first, so the cold-build-into-local-`./target` tax is
  avoided

