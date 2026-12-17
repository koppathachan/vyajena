## Context

Measured on 2026-12-17 on a developer Mac (own cargo target, tests run after a
build; CI's 2-core runners are slower):

| Layer | Tests | Start a server | Run time |
|---|---|---|---|
| `protocol` | 134 | 0 | 1.1 s |
| `server` | 477 | ~360 (TLS harness on a random port) | 18.6 s |
| `bot`, `tui`, `referee` | 27 | most (`bot`) | small |
| `client` | 406 | ~240 (`TestServer` + relay, one at a time) | 309 s |
| `bridge` | 56 | ~53 | 32 s |
| Flutter widget (`app/test/`, fake core) | 571 | 0 | 193 s |
| Simulator (`app/integration_test/`) | 4 flows | yes, plus a host peer | manual |

The server suite is fast because its tests run in parallel. The client suite
is slow because `client/tests/support/server.rs` lets one `TestServer` run at a
time: since all client tests became one binary, co-running heavy tests starved
a 2-core runner.

Which checks only slow tests prove today: the engine's handling of commits,
Welcomes and proposals (`on_commit_in`, `on_welcome`, `on_proposal`), re-add
and inactivity decisions, staged-commit recovery across a restart, connection
lifecycle and event order, and the unread rule (an SQL query reached through
`Client::chats()`). Commit authority itself is already pure in `protocol` and
has 27 fast tests.

A review of 247 slow tests whose spec tags also have fast tests (verdicts per
test kept outside the repo, in the session notes) found:

- 14 server and 32 client/bridge tests that repeat another test (DUP: a fast
  test makes the same check; DUP-HEAVY: another slow test does).
- About 85 PARTIAL: they overlap but also prove a full-path property.
- The rest check something no fast test does.

Main clusters: 12 of 13 bridge flow tests re-run a client test and add only a
type mapping; the outbox, resend and refusal tests run once per media kind
(image, audio, video); six server tests start six servers to read one
configured limit that is already tested without a server; revocation, "a second
main group is refused" and "federation link refused after hello" are each
tested three times.

## Goals / Non-Goals

**Goals:** fast tests prove the rules; slow tests prove the wiring, once per
flow; CI runs everything a change can break and nothing else.

**Non-Goals:** no behaviour change; no nightly run; no change to the Flutter
widget suite or the simulator tests in this change; no new test framework
(nextest, mocks crate).

## Decisions

### D1: CI selects tests per crate, by dependency

```mermaid
flowchart LR
  proto[proto/ + protocol/] --> server
  proto --> client
  server --> client
  client --> bridge
  server --> bridge
  inputs_s[deploy/ openspec/ proto/] -. declared inputs .-> server
```

`ci-changes.sh` reads the members and their path dependencies (dev ones
included) from the `Cargo.toml` files, so a new crate (`bot`, `tui`,
`referee`, `refereed`, `games-engine` today) is covered without editing the
script. It maps changed paths to crates, closes over dependents, and prints
the selected crates. A changed declared input selects only the crate whose
tests read it, not its dependents: it changes a test, not the crate's code.
`ci.yml` runs one `cargo test --locked -p <crate>...` over the selection. Workspace files (`Cargo.toml`, `Cargo.lock`, toolchain,
`.cargo/`, `pbgen/`) select every crate. Lint (fmt, clippy, `openspec
validate`) keeps its own trigger.

Alternative kept: a fast tier on every PR plus a nightly full run. Rejected by
the owner: tests run for what a change touches, and nothing runs only at night.

### D2: Declared test inputs, checked by a test

`ci-changes.sh` holds one list per crate of the repo paths outside the crate
that its tests read (for `server` today: `deploy/`, `openspec/specs/`,
`proto/`). A fast test in `server/tests/` scans every crate's `tests/` for
paths reached through `CARGO_MANIFEST_DIR` plus `..` or a `repo()` helper and
fails if one is not declared for that crate. A test that starts reading a
file CI does not watch then fails on the PR that adds the read.

### D3: One slow test per flow

A slow test (one that starts a server) MUST prove something only the full path
can: two devices converging, ordering across connections, durability across a
restart, TLS and auth, gRPC status mapping. Rule variants (each refusal, each
limit, each media kind) are fast tests. Media keeps one end-to-end test per
path (send, resend after expiry, refusal), run for one kind; the other kinds'
differences are content and pipeline tests, which are fast already.

The 46 DUP and DUP-HEAVY tests are deleted. The server's config-limit cluster
becomes one test that reads all limits from one server.

### D4: The engine's pure step (after H2)

```mermaid
flowchart LR
  net[stream / commands / tick] --> shell[Engine: async shell]
  shell -->|Input + now| step[engine::step: pure]
  step -->|Effects| shell
  shell --> io[send, store txn, emit, schedule, MLS storage]
```

First the lobby becomes an ordinary entry in the id-keyed group map with a
`main_id()` (audit H2), so each membership job exists once (`Rotate` and
`RotateIn` merge, and the like). Then decisions move into `client::engine::step`:

- input: a parsed server frame, a job, a tick carrying `now`, a send result;
- state: the engine's bookkeeping (in flight, deferred, server epochs, wedged
  groups, re-add prompts, job queue) as plain data;
- output: a list of effects for the shell to run in order.

MLS processing stays in the shell as an effect boundary: the step receives the
verification and processing result as data (for example "commit from leaf 3,
adds [..], removes [..], certificate check passed") and decides what follows.
The step never imports `tokio`, `crate::net`, `crate::store`, or reads the
clock. A fast test checks those imports, the way `operator_agnostic.rs` already
scans sources.

Alternative kept: an in-memory transport so the slow tests run faster
unchanged. Rejected for now: it speeds the top of the pyramid without moving
checks down.

### D5: Pure cores are public modules, tested from `tests/`

The tests-only-in-`tests/` rule stays. A pure core is a `pub` module of its
crate (`client::engine::step`), documented as an internal API; the app still
goes only through `Client`. A separate crate was rejected as more Cargo setup
for no extra safety today.

### D6: Server commit decision over values

`Group::check_commit` keeps parsing, the epoch check, OpenMLS processing and
certificate checks, which need OpenMLS leaves and the device rows. What it
decides afterwards becomes a public pure function over values
(`membership::decide_commit`): per-kind commit authority with the DM's two
users, a device added twice, a re-add whose old leaf is not removed, and the
group-kind extension of each added leaf. Fast tests cover each rule.

Spec fixed during apply: the first draft asked the whole review to read
loaded rows. The certificate checks take OpenMLS `LeafNode`s and look up
devices that are known only after parsing, so a snapshot loaded beforehand
does not fit; the decision after the review is where the server's own rules
live, and that is what moved.

### D7: Bridge tests check the mapping

`bridge/src/map.rs` conversions and error mapping get fast tests over values.
One bridge smoke test keeps the full path (join, send, receive). The ignored
host peers for the simulator tests stay.

## Targets

Planned against measured, after this change (developer Mac, run time after
the build):

| Layer | Before | Planned | After |
|---|---|---|---|
| client slow tests | ~240 | ~90 | ~205 |
| client fast tests | ~166 | ~350 | ~220 |
| client suite | 309 s | < 120 s | ~300 s |
| bridge | 56 tests, 32 s | ~10 slow + mapping | 49 tests (1 smoke flow), 25 s |
| server | 477 tests, 18.6 s | unchanged | 464 tests, 24 s |

Revised by the owner during apply: the pure step moved the engine's rules
into 42 fast tests, but only 2 slow tests matched a fast one in tag and
scenario. The rest are distinct full-path flows (devices converging, MLS
epochs across the real server, restart, TLS), so D3 keeps them. Their cost is
the server-per-test, one at a time; making each cheaper (an in-memory
transport, more server slots) is left to a later change.

Found while slicing the step: the `openspec/config.yaml` invariant said every
client refuses a server Remove whose target leaf's certificate still
verifies. That gate was dropped by `membership-liveness-split` (its design:
revocation keeps the identity key, so the gate blocked legitimate Removes);
the spec and the code refuse only a Remove of the device's own still-valid
leaf. The invariant text and `docs/architecture-decisions.md` were updated to
match, with the owner's approval; no code changed.

## Risks / Trade-offs

- [Deleting a test that proved more than the review saw] → delete only DUP and
  DUP-HEAVY, each against a named surviving test, in a PR that lists both.
- [The step refactor changes engine behaviour] → it lands after H2 in small
  moves, each with the existing slow tests still passing before any is
  removed; slow tests are removed only once a fast test names the same spec
  tag and scenario.
- [Dependency selection skips a needed run] → the selection closes over
  dependents, any workspace file selects all, and D2's test catches new file
  reads.

## Migration Plan

Order and sessions are in `tasks.md`. Nothing deploys.

## Open Questions

None.
