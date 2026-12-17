Sessions are grouped so that no two running at once touch the same files.
Wave 1 runs S1, S2 and S3 in parallel. Wave 2 runs S4 (after S2 and S3) and S5
(after S1) in parallel. No proto changes.

## 1. CI selection (session S1: `.github/`, `server/tests/server.rs`, new `server/tests/server/test_inputs.rs`)

- [x] 1.1 `ci-changes.sh`: per-crate outputs (`protocol`, `server`, `client`, `bridge`), closed over dependents; workspace files select all; declared inputs per crate (`server`: `deploy/`, `openspec/specs/`, `proto/`)
- [x] 1.2 `ci.yml`: one `cargo test -p <crate> --locked` step per selected crate, keeping the required job names; lint keeps its trigger
- [x] 1.3 Declared-inputs test; tests `test-pyramid/test-inputs-outside-a-crate-are-declared`
- [x] 1.4 Scenario checks of `ci-changes.sh` against fixed diffs in `.github/scripts/release-scripts-test.sh` (client-only, protocol, spec-only); tests `test-pyramid/ci-runs-the-tests-of-every-crate-a-change-can-break`

## 2. Duplicate slow tests (session S2: `client/tests/client/*.rs`, `bridge/tests/`, `server/tests/server/*.rs`; not `server/tests/server.rs` or `client/tests/client.rs`)

- [x] 2.1 Delete the server DUP and DUP-HEAVY tests, each against the named surviving test in the PR text; fold the config-limit cluster into one test
- [x] 2.2 Delete the client DUP and DUP-HEAVY tests; keep one end-to-end test per media path, for one kind
- [x] 2.3 Bridge: fast tests of the `map.rs` conversions and error mapping; keep one smoke flow; delete the flow tests that re-run a client test
- [x] 2.4 Record the client and bridge suite times before and after in the PR; tests `test-pyramid/a-slow-test-proves-only-what-the-full-path-can`

## 3. Engine group map, audit H2 (session S3: `client/src/engine/`)

- [x] 3.1 The lobby becomes an entry in the id-keyed group map with `main_id()`; the per-group job pairs (`Rotate`/`RotateIn`, server Removes, and the like) merge
- [x] 3.2 One `check_fetched` path; `prepare()` split per job; the existing client tests pass unchanged

## 4. Engine pure step (session S4, after S2 and S3: `client/src/engine/`, `client/tests/`)

- [x] 4.1 `client::engine::step`: state, inputs, effects; the async engine runs the effects; the existing slow tests pass unchanged
- [x] 4.2 Step-purity test; tests `test-pyramid/the-engine-decides-in-a-pure-step`
- [x] 4.3 Fast tests for commit, proposal and Welcome handling, re-add, inactivity, recovery and the unread rule, under their existing spec tags; tests `test-pyramid/engine-rules-are-tested-without-a-server`
- [x] 4.4 Remove the slow tests the new fast tests replace, keeping one per flow; record the client suite time and slow-test count (target revised by the owner: see design, Targets)

## 5. Server commit review over values (session S5, after S1: `server/src/membership/group.rs`, `server/tests/`)

- [x] 5.1 `membership::decide_commit`: the decision after the review as a pure function; `check_commit` calls it
- [x] 5.2 Fast tests of each decision rule; tests `test-pyramid/the-server-decides-commits-over-values`

## 6. Docs

- [x] 6.1 `docs/architecture-decisions.md` "Testing" section: the pyramid, one slow test per flow, CI selection
