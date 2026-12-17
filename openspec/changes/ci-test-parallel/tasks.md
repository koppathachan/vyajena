## 1. CI

- [x] 1.1 `.config/nextest.toml`: `ci` profile, no retries, no fail-fast
- [x] 1.2 `ci.yml`: `rust-test` matrix of four nextest partitions over the `ci-changes.sh` crates; `cargo build` aggregates; tests `test-build-speed/ci-runs-the-tests-in-parallel-partitions`
- [x] 1.3 `ci-changes.sh`: `.config/` tests every crate, with a scenario in `release-scripts-test.sh`

## 2. Flakes

- [x] 2.1 `referee.rs`: `wait_game_start` waits for the given game's start card, not any game tile

## 3. Evidence

- [x] 3.1 Workspace under nextest three times locally, green
- [ ] 3.2 CI green on the PR, before and after timings in its description
