## Why

An audit of `main` before the next deploy found hygiene issues in a public repository:
a deploy that fails half-way can leave its staged secrets on the server, the
referee's config file (which holds an owner-pasted invite on first run) is
world-readable, CI actions are pinned by tag, some specs and archived changes name
real people, devices and owner-private procedures, one test names no requirement,
and a few slow tests check what a fast test can.

## What Changes

- **Deploy:** the staging folder on the server is removed by the exit trap as well as
  at the end, so a failed deploy or provision leaves nothing behind.
  `/etc/refereed/refereed.toml` is installed `0640 root:refereed`.
- **CI:** every action in `ci.yml` is pinned to a full commit SHA, the tag in a
  comment, as the release workflows already are.
- **Text:** real usernames and device details in specs and changes become
  placeholders; owner-private procedure detail leaves the archived changes.
- **Tests:** one wrong spec tag is fixed; logic checks move from server-starting tests
  to fast tests; fixed sleeps become waits on a condition; two duplicate slow flows go.

## Capabilities

### New Capabilities

### Modified Capabilities

- `release-automation`: Actions pinned to commit SHAs covers every workflow.
- `server-deployment`: adds "Deploy leaves no staged secrets" and "Private configs
  stay private".

## Impact

- `deploy/server/deploy.sh`, `deploy/server/provision.sh`, `.github/workflows/ci.yml`.
- Tests in `server/`, `client/`, `notifier/` and `games-engine/`.
- No proto, app or server behaviour change.
