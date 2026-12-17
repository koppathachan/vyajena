## Context

Measured on main (run 50100287024, commit e62ebd1), job `cargo build`:

| Step / binary | Time |
|---|---|
| `cargo build --tests` | 26 s |
| test compile inside `cargo test` | 58 s |
| `bot` | 36 s |
| `bridge` | 150 s |
| `client` (411 tests) | 1026 s |
| `server` | 145 s |
| `protocol` and the rest | ~5 s |
| job total | 24.5 min |

All binaries run one after another; inside `client` (and `bridge`, `bot`,
which share its support code) one test server runs at a time. Locally the
client suite takes 300 s wall for 89 s user CPU: the end-to-end tests wait on
the network, timers and polls far more than they compute. The time is test
execution, not compilation.

The repository is public, so the standard `ubuntu-latest` runner (4 vCPU) is
free. Larger runners are billed per minute even for public repositories, so
they are not used.

## Decisions

### D1: nextest partitions as parallel jobs

`cargo nextest run --partition count:N/4` splits the selected tests evenly
across four matrix jobs. Each job builds with a shared `rust-cache` key (only
partition 1 saves it) and installs nextest from a prebuilt binary
(`taiki-e/install-action`). The crate selection from `ci-changes.sh` is passed
as `-p` flags, unchanged. `--no-tests=pass` lets a partition with no tests
pass. Alternatives: one job with nextest (one 4-core runner, still bounded by
it); a matrix by crate (client alone would still take most of the time);
building once and sharing a nextest archive (adds an upload/download and a
serial build job; the cached build per job is about as fast).

### D2: The server semaphore stays, for plain `cargo test`

Under nextest each test is its own process, so the in-process semaphore
(`VYAJENA_TEST_SERVER_LIMIT`, default 1) never blocks; nextest's thread count
(the CPU count) bounds how many servers run at once. The semaphore keeps plain
`cargo test` as it was. Its original reason (2-core runners starving) does not
recur on 4 cores with mostly-waiting tests; three local runs and the CI runs
are the evidence.

### D3: `cargo build` is the aggregate

Branch protection requires the check named `cargo build`. The matrix jobs are
named `cargo test (N/4)`, and a `cargo build` job with `if: always()` passes
only when the `changes` job succeeded and the matrix succeeded or was skipped.

### D4: No retries

The `ci` nextest profile sets `retries = 0` and `fail-fast = false`: a flaky
test fails the check and every failure is reported, rather than passing on a
second try.

### Spec fix

`test-pyramid`'s CI requirement named the command `cargo test -p <crate>`; the
rule is which crates run, so it now says "the tests (`-p <crate>`)".

## Risks

- A test that relied on sharing a process with another (a cached static) gets
  its own copy per process: the server's RSA test key is regenerated per push
  test (optimised, fast). No test relies on process-shared state otherwise.
- Four jobs use four runners' minutes; free for this public repository.
