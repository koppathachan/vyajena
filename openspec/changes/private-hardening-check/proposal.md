## Why

The repository is public. `deploy/server/check.sh` spelled out, check by check, how
the server host is hardened, which tells an attacker what to probe. The owner decided
to remove it fully: the hardening check now lives only in the owner's private
settings folder (`~/.vyajena-relay/check.sh`), next to the other private deployment
files.

## What Changes

- **Deploy:** `deploy/server/check.sh` is deleted. Scripts, config comments and server
  comments that named it point to the private hardening check
  (`~/.vyajena-relay/check.sh`).
- **Tests:** the CI tests that read `check.sh` drop those parts; their assertions about
  the other deploy files stay.
- **Docs:** `README.md`, `CLAUDE.md`, `docs/architecture-decisions.md` and the open
  changes name the private hardening check instead.
- **Spec:** the Hardening check requirement says the check is private and the
  repository holds no copy; its host-specific scenarios go.

## Capabilities

### Modified Capabilities

- `server-deployment`: Hardening check; Status display install and check; Review
  admin invite hand-off.

## Impact

- No code, proto, app or server behaviour change.
- The owner runs `~/.vyajena-relay/check.sh` where they ran `deploy/server/check.sh`.
