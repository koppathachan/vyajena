## ADDED Requirements

### Requirement: CI runs the tests in parallel partitions
CI SHALL run the Rust tests of the crates `ci-changes.sh` selects with `cargo
nextest`, each test in its own process, split into four partitions (`--partition
count:N/4`) that run as parallel jobs on the free standard runner. The nextest
`ci` profile SHALL NOT retry a failed test. The required check `cargo build`
SHALL pass only when every partition passed or none ran. A change under
`.config/` SHALL test every crate. `.github/workflows/ci.yml`,
`.config/nextest.toml` and `.github/scripts/ci-changes.sh` enforce it.

#### Scenario: The client tests no longer run one at a time
- **WHEN** a pull request selects `client`
- **THEN** its end-to-end tests are spread over four jobs and run in parallel
  inside each, not behind the one-server-at-a-time semaphore

#### Scenario: A failing partition fails the required check
- **WHEN** one test in partition 2 fails
- **THEN** `cargo test (2/4)` fails, it is not retried, and `cargo build` fails

#### Scenario: A nextest config change runs every crate
- **WHEN** a pull request changes only `.config/nextest.toml`
- **THEN** `ci-changes.sh` selects every crate
