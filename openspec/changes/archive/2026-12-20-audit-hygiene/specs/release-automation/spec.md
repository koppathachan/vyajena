## MODIFIED Requirements

### Requirement: Actions pinned to commit SHAs
Every `uses:` of an action outside this repository in any workflow SHALL name a
full 40-character commit SHA, followed by a comment naming the version.
`release-guard.sh` enforces it for the release workflows at the start of every
release run, and `release-workflows-check.sh` for every workflow on every pull
request.

#### Scenario: Unpinned action
- **WHEN** `release-app.yml` says `uses: actions/checkout@v7`
- **THEN** the guard fails before any build and names the line

#### Scenario: Pinned action
- **WHEN** it says `uses: actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1 # v7.0.1`
- **THEN** the pin check passes

#### Scenario: Unpinned action in the test workflow
- **WHEN** `ci.yml` says `uses: Swatinem/rust-cache@v2`
- **THEN** `release-workflows-check.sh` fails and names the line
