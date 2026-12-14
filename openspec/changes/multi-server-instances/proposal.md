## Why

Today one box runs one logical server (the review server already proves a second,
fully-isolated instance is possible). The owner wants to run **several independent
servers on one host**, each with its own admin — so a friend can be the sole admin of
their own server on the owner's box. This is the Phase-1 packaging step, and the
prerequisite for testing server-to-server federation (needs two servers to exist).

Scope is **scenario 1 only**: one *trusted host* (the host owner) running one independent
server instance per admin. Mutual distrust between admins is explicitly out of scope —
a single box is one host trust domain (see Impact).

## What Changes

- Generalise deployment from the two hand-written units (`vyajena.service`,
  `vyajena-review.service`) to a **templated `vyajena@<name>.service`** unit
  (`%i` → `/etc/vyajena/<name>/config.toml`).
- Each instance is fully isolated: own `server_id`, SQLite DB, `key_dir`, config, own
  **system user + systemd sandbox**, and own relay port/tunnel. Crash and
  process-level compromise stay contained to one instance.
- A **host-only provisioning script** in `deploy/server/` (extend `deploy.sh` or add
  `provision.sh <name>`) that writes the per-instance config + data/key dirs, installs
  the unit, and points/stands up the instance's relay. No network/API path to create a
  server — host access is the authority (mirrors `admin-reset`/`review-invite`).
- `check.sh` guards: a real instance must **never** set `[review]`; per-instance dirs
  are 0700, owned by the instance user.
- Document the **trust boundary**: root/host can read any co-located instance's DB
  (metadata) and `key_dir` (impersonate/DoS it) but never message content (E2EE).

No server-code change and **no `.proto` change** — this is packaging, config, and
deploy tooling only. First start of each instance mints its own owner-admin bootstrap
invite via the existing bootstrap path.

## Capabilities

### New Capabilities
- `server-instances`: process-per-server isolation on one box (own identity/DB/keys/
  user/sandbox per instance), the one-box-one-host-trust-domain boundary, and
  host-only provisioning as the sole authority to stand an instance up.

### Modified Capabilities
- `server-deployment`: the `vyajena@<name>.service` instance template, per-instance
  config/data/key layout under `/etc/vyajena/<name>/`, the provisioning script, and
  the `check.sh` guards for multi-instance hosts.

## Impact

- `deploy/server/` (`deploy.sh`/`provision.sh`, `vyajena.service` → template,
  `check.sh`, `harden.sh`, `nftables.conf`), `deploy/relay/` (per-instance port/tunnel).
- `server/src/runtime/config.rs` — no new fields required (uses existing `server_id`,
  `listen_address`, `public_address`); confirm per-instance paths resolve.
- Operational docs. No proto, no `server`/`client` code, no schema change.
- Explore basis: `openspec/changes/multi-tenant-server/exploration.md` §3, §9.
