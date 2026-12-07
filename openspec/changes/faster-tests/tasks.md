# Tasks

## 1. Dev profile (D1)
- [x] 1.1 Add `[profile.dev] debug = "line-tables-only"` to the workspace
  `Cargo.toml`, keeping the existing per-package `opt-level = 3` overrides.
- [x] 1.2 Measure before/after: `touch client/src/lib.rs && time cargo test
  -p client --no-run` and binary size, on an exclusively-held shared target;
  record the numbers in `docs/test-speed-investigation-2026-12-06.md`.
  (302 s → 263 s, ~13 %; macOS executables unchanged — debuginfo is unpacked.)
- [x] 1.3 Confirm a panicking test still prints `file:line` and a
  `RUST_BACKTRACE=1` backtrace shows lines.

## 2. One test binary per crate (D2)
- [ ] 2.1 Spike on `protocol` first (smallest): move `protocol/tests/*.rs` into
  `protocol/tests/protocol/<area>.rs` modules under one `tests/protocol.rs`;
  keep every `// spec:` tag; confirm `cargo test -p protocol` passes and
  `--no-run` lists one executable. Record the relink before/after.
- [ ] 2.2 Repeat for `client` (exclude nothing; all are owned by the crate).
- [ ] 2.3 Repeat for `server`.
- [ ] 2.4 Repeat for `bridge`, but KEEP `app_peer` and `app_peer_images` as
  separate `#[ignore]`d binaries; verify `app/integration_test/run.sh <device>
  chat` and `images` still build and resolve the peer executables.
- [ ] 2.5 Scan the moved tests for process-isolation assumptions (env-var set,
  process-global state, `process::exit`); fix or keep isolated any that need it.
- [ ] 2.6 `cargo test --workspace`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo fmt --check` all clean.

## 3. Worktrees share the target (D3)
- [x] 3.1 Add a `make worktree NAME=<name>` target: `git fetch origin && git
  worktree add ../vyajena2-wt/$(NAME) origin/main && cp .cargo/config.toml
  ../vyajena2-wt/$(NAME)/.cargo/config.toml`.
- [x] 3.2 Add a "Working with worktrees" note to `README.md` and the CLAUDE
  worktree section: copy `.cargo/config.toml` into any new worktree first.
- [x] 3.3 Verify `cargo metadata` in a `make worktree` worktree reports the
  shared `target_directory`. (Verified in a config-equipped worktree; `make -n
  worktree` recipe expansion checked without creating a stray worktree.)

## 4. Evidence & docs
- [x] 4.1 Update `docs/test-speed-investigation-2026-12-06.md` with the final
  before/after numbers from 1.2 (2.x/R3 still pending owner sign-off on Q1).
- [ ] 4.2 (If Q2 = yes) open a follow-up change for `cargo-nextest`.
