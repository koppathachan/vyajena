## Why

The test suite is slow to build, and the cost is **compile/link**, not test
execution. Measured on current `main` (`737cdb4`), this Mac, against the shared
external-disk cargo target (full data in `docs/test-speed-investigation-2026-12-06.md`):

- The workspace has **~142 integration-test binaries** (client 50, server 52,
  bridge 25, protocol 15). Each is a separate crate that re-monomorphizes the
  lib's generics and statically links ~56 MB of code (openmls, tonic, prost,
  rusqlite, image, rsa, opus).
- Editing any workspace lib re-links every dependent test binary. Measured:
  `touch client/src/lib.rs` → `cargo test -p client --no-run` = **5m52s** (51
  binaries re-linked, serial, ~5–7 s each). A whole-suite `cargo test
  --workspace --no-run` = **~27 min**, and it is link-bound (CPU ≈ wall).
- Run phase is minor: client's ~50 binaries run in ~5 min; the bottleneck is
  the build, not the tests.
- A fresh `git worktree` builds **cold (~20 min) into a 20 GB local `./target`**,
  because `.cargo/config.toml` (which points builds at the shared target) is
  git-ignored and not copied into new worktrees. The team runs many worktrees,
  so this tax recurs constantly.

These make the red/green loop slow for a test-driven project and slow CI cold
builds.

## What Changes

- **Line-table debuginfo in the dev profile.** `Cargo.toml` sets
  `[profile.dev] debug = "line-tables-only"`, so test binaries are much smaller
  and link faster while panics and backtraces keep `file:line`. Keeps the
  existing per-package `opt-level = 3` overrides for the crypto/codec crates.
- **Consolidate each crate's integration tests into one binary.** The files in
  `client/tests/`, `server/tests/`, `protocol/tests/` and `bridge/tests/`
  become modules of a single per-crate harness (`tests/<crate>.rs`), so a
  workspace-lib edit re-links ~4 binaries instead of ~142, and each lib's
  generics monomorphize once per crate instead of once per file. The
  `// spec: <capability>/<title-slug>` tags move into the modules unchanged.
  The bridge host peers `app_peer` and `app_peer_images` stay as separate
  `#[ignore]`d binaries, because `app/integration_test/run.sh` builds them by
  name.
- **Worktrees build into the shared target.** A `make worktree NAME=<name>`
  target creates the worktree off `origin/main` and copies `.cargo/config.toml`
  into it, and README/CLAUDE "Working with other sessions" tells every session
  to do so, so no worktree silently builds cold into the internal path.

No `.proto` change. No change to `app/` sources, `server/src`, `client/src`,
`protocol/src` or private deploy tooling. Only `Cargo.toml`, the `tests/` layout, `Makefile`,
and docs.

### Open decisions this change resolves

None from `docs/architecture-decisions.md`. It needs owner answers, recorded in
`design.md` "Questions for the owner": Q1 (accept consolidating the per-file
test layout, which trades one-file-per-area for build speed) and Q2 (whether to
also adopt `cargo-nextest` as the local runner — deferred here, not required).

## Capabilities

### New Capabilities

- `test-build-speed`: how the test build is kept fast — debuginfo level, one
  test binary per crate, and worktrees sharing the cargo target — and what each
  rule is enforced by.

### Modified Capabilities

None in `openspec/specs/`.

## Impact

- Changed: `Cargo.toml` (dev profile `debug`), `Makefile` (`worktree` target),
  `client/tests/`, `server/tests/`, `protocol/tests/`, `bridge/tests/`
  (file → module layout; `app_peer*` unchanged), `README.md` / `CLAUDE.md`
  (worktree note), `docs/test-speed-investigation-2026-12-06.md` (evidence).
- Unchanged: all crate sources, the proto contract, private deploy tooling, the server and
  relay, CI's job structure (CI inherits the faster profile automatically).
- Risk: consolidation is a mechanical but wide refactor of `tests/`; a test
  that relied on being its own process (e.g. a global-state or env-var test)
  must be checked. `debug = "line-tables-only"` reduces `lldb` variable
  inspection (file:line and backtraces are kept), which this test-driven
  workflow rarely relies on.
