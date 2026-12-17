## Why

The required `cargo build` check takes ~24.5 min on main (run 50100287024):
26 s to build, 24 min in `cargo test`. The client binary alone takes 1026 s,
because `client/tests/support/server.rs` lets one `TestServer` run at a time
in the process, and ~205 client tests start one. Those tests mostly wait: the
local client suite takes 300 s of wall time for 89 s of CPU. The runner has 4
cores (public repository, standard `ubuntu-latest`).

## What Changes

- **CI runs the tests with `cargo nextest`, in four partitions.** The
  `rust-test` matrix job runs `cargo nextest run --partition count:N/4` over the
  crates `ci-changes.sh` selects; each partition is its own runner. Each test
  runs in its own process, so the per-process server semaphore no longer
  serializes the end-to-end tests.
- **`cargo build` stays the required check.** It becomes a small job that
  passes when every partition passed or none ran.
- **A `.config/` change tests every crate,** like the other workspace files.
- **A flaky referee test is fixed.** `wait_game_start` matched any game tile,
  so an earlier game's result card let Bob join the next game before its
  start arrived (it failed ~1 in 3 runs, under `cargo test` too).
- No test is deleted. Plain `cargo test` still works locally, unchanged.

## Capabilities

### New Capabilities

### Modified Capabilities
- `test-build-speed`: adds how CI runs the tests (nextest, partitions, no
  retries).

## Impact

`.github/workflows/ci.yml`, `.config/nextest.toml`, `.github/scripts/ci-changes.sh`
and its scenario test, `client/tests/client/referee.rs`, the semaphore doc in
`client/tests/support/server.rs`, README and CLAUDE test commands. The
`test-pyramid` change's CI requirement now says "the tests (`-p <crate>`)"
instead of `cargo test -p <crate>`.
