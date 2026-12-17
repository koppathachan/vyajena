## ADDED Requirements

### Requirement: CI runs the tests of every crate a change can break
CI SHALL run `cargo test -p <crate>` for every crate whose files changed, for
every crate that depends on one of them (protocol → server, client, bridge;
server → client and bridge, whose tests start it; client → bridge), and for
every crate whose declared test inputs changed; a change to a workspace file
(`Cargo.toml`, `Cargo.lock`, the toolchain file, `.cargo/`, `pbgen/`, `ci.yml`,
`ci-changes.sh`) SHALL run every crate. CI SHALL NOT rely on a scheduled run
for coverage. `.github/scripts/ci-changes.sh` and `.github/workflows/ci.yml`
enforce it.

#### Scenario: A client-only change skips the server tests
- **WHEN** a pull request changes only `client/src/engine/mod.rs`
- **THEN** `ci-changes.sh` selects `client` and `bridge` and CI runs `cargo
  test -p client` and `cargo test -p bridge`, not `cargo test -p server`

#### Scenario: A protocol change runs every crate
- **WHEN** a pull request changes `protocol/src/group_membership.rs`
- **THEN** CI runs the tests of `protocol`, `server`, `client` and `bridge`

#### Scenario: A spec-only change runs the tests that read specs
- **WHEN** a pull request changes only `openspec/specs/server-instances/spec.md`
- **THEN** `ci-changes.sh` selects `server`, whose declared inputs include
  `openspec/specs/`, and CI runs `cargo test -p server`

### Requirement: Test inputs outside a crate are declared
Every repo path outside a crate that the crate's tests read SHALL be declared
as an input of that crate in `.github/scripts/ci-changes.sh`. A fast test in
`server/tests/` SHALL fail when any crate's tests read a repo path outside
their crate that is not declared for it. The test enforces it.

#### Scenario: An undeclared read fails
- **WHEN** a developer adds a client test that reads `deploy/relay/relay.conf`
  and `client` declares no `deploy/` input
- **THEN** the declared-inputs test fails and names the file and the crate

### Requirement: A slow test proves only what the full path can
A slow test SHALL cover only a flow or invariant that needs the full path. A
slow test is one that starts a server (`TestServer` in `client/tests/support/`,
the harness in `server/tests/support/`, or the bridge's equivalents); the full
path is needed for devices converging, ordering across connections,
durability across a restart, TLS and authentication, and gRPC status mapping.
Each such flow SHALL have exactly one slow test; each rule
variant (a refusal, a limit, a media kind) SHALL be a test that starts no
server. Review enforces it, against the slow-test list in the change that adds
the test.

#### Scenario: A new refusal is a fast test
- **WHEN** a change adds a new upload refusal for video
- **THEN** its test calls the pipeline or the step directly and starts no
  `TestServer`; the existing image end-to-end refusal test stays the only slow
  one

#### Scenario: Duplicate slow tests are gone
- **WHEN** a reviewer looks for the per-media outbox resend test
- **THEN** it exists once end to end, for one media kind

### Requirement: The engine decides in a pure step
The client SHALL expose a public `client::engine::step` module whose step
function takes the engine state and one input (a parsed server frame, a job,
a tick carrying the current time, or a send result) and SHALL return the new
state and a list of effects for the async engine to run; the module SHALL NOT
import `tokio`, `crate::net` or `crate::store`, nor read the system clock. MLS
processing results reach the step as data. A fast test in `client/tests/` that
scans the module's imports enforces it.

#### Scenario: An envelope waits behind an own commit without a server
- **WHEN** a test feeds the step a commit from Bob's device while this
  device's own commit awaits its `SendResult`, then `Accepted` for the own
  commit at a higher `server_seq`
- **THEN** the step holds Bob's commit, and on `Accepted` returns effects that
  process it in the old epoch before merging the own commit, with no network,
  store or clock touched

#### Scenario: The import check catches I/O
- **WHEN** a developer adds `use crate::store::Store;` to the step module
- **THEN** the step-purity test fails

### Requirement: Engine rules are tested without a server
Each engine rule SHALL have tests that start no server: commit, proposal and
Welcome handling; automatic and manual re-add; inactivity; staged-commit
recovery; the unread rule. Each such test SHALL carry the rule's existing
`// spec:` tag. A slow test for the same rule SHALL be removed
only after such a test names the same tag and scenario. The client test suite
enforces it.

#### Scenario: Recovery is a fast test
- **WHEN** a test gives the step a recovered `CommitPurpose` for a staged
  re-add and a tick
- **THEN** the step resumes the re-add, tagged `// spec:
  client-runtime/resume-a-staged-own-commit-across-a-restart`, with no
  `TestServer`

### Requirement: The server decides commits over values
The server's commit decision SHALL be a public pure function over the reviewed
proposals as values: the group kind, the committer, each proposal's sender and
kind, the added and removed devices, each added leaf's extensions, and whether
an added device is still a member. It SHALL apply the per-kind commit
authority (with the DM's two users), refuse a device added twice, refuse
re-adding a member whose old leaf is not removed, and refuse an added leaf
without its group kind's extension. Certificate checks, which need the OpenMLS
leaf, stay in `GroupState`. Server tests that open no database enforce it.

#### Scenario: A peer add in a DM is refused without SQLite
- **WHEN** a test decides a commit in Alice and Bob's DM in which Bob's device
  adds a device of Carol, given as values
- **THEN** the decision is a policy rejection, and no database is opened

#### Scenario: A re-add without the Remove is refused
- **WHEN** a test decides an admin's commit in the lobby that adds Bob's tablet
  while Bob's tablet is still a member and no Remove of its old leaf is in the
  commit
- **THEN** the decision is a policy rejection
