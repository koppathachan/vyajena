## Why

An audit of `main` found hygiene issues in a public repository: private operations
tooling and its details live in the repo, CI actions are pinned by tag, some specs
and archived changes name real people, devices and owner-private procedures, one
test names no requirement, and a few slow tests check what a fast test can.

## What Changes

- **Ops tooling:** the private deployment tooling leaves the repository and is kept
  by the owner. Public build and local-development scripts move to `tools/`. Specs,
  docs and the README describe deployment in one generic line.
- **CI:** every action in every workflow is pinned to a full commit SHA, the tag in
  a comment, and the pin check covers every workflow.
- **Text:** real usernames and device details in specs and changes become
  placeholders; owner-private procedure detail leaves the archived changes.
- **Tests:** one wrong spec tag is fixed; logic checks move from server-starting tests
  to fast tests; fixed sleeps become waits on a condition; duplicate slow flows go.

## Capabilities

### New Capabilities

### Modified Capabilities

- `release-automation`: Actions pinned to commit SHAs covers every workflow.

## Impact

- `tools/`, `.github/`, `README.md`, `docs/`, `openspec/`, `Makefile`.
- Tests in `server/`, `client/`, `notifier/` and `games-engine/`.
- No proto, app or server behaviour change.
