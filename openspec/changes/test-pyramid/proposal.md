## Why

The suite is strong but top-heavy. Of 1,062 Rust tests, about 513 start an
in-process server. The client crate is the bottleneck: 404 tests take 309 s,
because every test that starts a `TestServer` runs one at a time behind a
one-slot semaphore. The engine decides and does I/O in the same async methods,
so its rules (commit handling, Welcome handling, re-add, recovery) can only be
proved end to end. A review of the slow tests found 46 that repeat a check
already made by a fast test or by another slow test.

CI also picks tests by changed paths, but a test can read a file outside its
crate. `server/tests/server/deploy_files.rs` reads `openspec/specs/…`, but an
`openspec/`-only change runs lint and no `cargo test`, so such a change can
break a server test without CI noticing.

## What Changes

- **CI picks tests per crate, by dependency.** A change runs the tests of every
  crate it touches and of every crate that depends on one (protocol → server,
  client, bridge; server → client, bridge, whose tests start it; client →
  bridge). Repo files a crate's tests read (`deploy/`, `openspec/`, `proto/`)
  are declared inputs of that crate. No nightly run: everything a change can
  break runs on its PR.
- **A fast test keeps the declared inputs honest.** It fails when a test reads a
  repo path that is not declared for its crate.
- **One slow test per flow.** A test that starts a server covers a flow or an
  invariant only the full path can prove. Rule variants are unit tests. The 46
  duplicate slow tests are deleted; each flow keeps one.
- **The engine decides in a pure step.** The lobby joins the id-keyed group map
  first (audit H2). Then a public `client::engine::step` module takes the
  engine state and one input (a server frame, a job, a tick with the time) and
  returns effects (send, store, emit, schedule) without touching the network,
  the store, the clock or tokio. The async engine only runs those effects. The
  engine's rules are then tested in `client/tests/` without a server.
- **Bridge tests check the mapping without a server.** One bridge smoke test
  keeps the full path.
- **The server decides commits over values.** What `check_commit` decides
  after its certificate checks (per-kind authority, re-add with its Remove,
  a device added twice, the group-kind extension) is a pure function, tested
  without a database.

Targets were client slow tests 240 → about 90 and the client suite 309 s →
under 120 s. The owner revised them during apply (see design, Targets): the
remaining slow tests are distinct full-path flows, and speeding them up is a
separate change.

## Capabilities

### New Capabilities

- `test-pyramid`: how tests are chosen in CI, where each kind of check lives,
  and the engine's pure decision step.

### Modified Capabilities

None. The existing `test-build-speed` requirements (one test binary per crate,
the dev profile, the shared target) stay as they are.

## Impact

- Open decisions resolved: test selection in CI (per crate, by dependency, no
  nightly run); the home of pure cores (public modules in their crate, tested
  from `tests/`; the tests-only-in-`tests/` rule is kept).
- `.proto` files touched: none.
- Code: `.github/scripts/ci-changes.sh`, `.github/workflows/ci.yml`,
  `client/src/engine/`, `server/src/membership/group.rs`, `bridge/tests/`,
  `client/tests/`, `server/tests/`.
- No invariant in `openspec/config.yaml` changes. Behaviour on the wire and on
  devices does not change.
