# Tasks — multi-server-instances

Deploy/config only. No `proto/`, `protocol/`, `server/` or `client/` code change.
Verifiable here: `shellcheck`, unit-file lint, config rendering. NOT verifiable here:
a live `check.sh`/`deploy.sh` run (needs the host) — those tasks are ticked only after
a box run.

## 1. Instance systemd template
- [x] 1.1 Add `deploy/server/vyajena@.service` with the full sandbox from
  `vyajena.service`, `%i`-parameterised: `--config /etc/vyajena/%i/config.toml`,
  `StateDirectory=vyajena-%i`, `User=vyajena-%i`. Push is opt-in per instance
  (a drop-in re-points ExecStart with `--push`); the base template omits it.
- [x] 1.2 Real and review units already carry directives identical to the
  template's sandbox (asserted by `sandbox_settings` equality in `deploy_files.rs`);
  kept as-is (additive) so the live servers do not move (design D2/D3/D7).
- [ ] 1.3 `systemd-analyze security vyajena@.service` exposure ≤ 1.5 (the `check.sh`
  cap). *(box)*

## 2. Per-instance layout + config
- [x] 2.1 `deploy/server/instance.toml` renders per-instance (via `render.sh
  instance-config <name>`) to `/etc/vyajena/<name>/config.toml`,
  `database_path=/var/lib/vyajena-<name>/server.sqlite`,
  `key_dir=/var/lib/vyajena-<name>/keys` (test: parses as a valid `Config`).
- [x] 2.2 Keep the live real instance at `/etc/vyajena/config.toml` on its current
  `vyajena.service` unit (design D2); the `vyajena@real` alias is deferred, so no path
  move for the live server.

## 3. network.conf instance table
- [x] 3.1 Add the `INSTANCES` table (name:loopback_port:relay_port rows) to
  `deploy/network.conf.example` alongside the fixed real/review ports, preserving
  "no real addresses/ports in the repo".
- [x] 3.2 `deploy/network.sh` parses the table into three parallel indexed arrays
  (`INSTANCE_NAMES` / `INSTANCE_LOOPBACKS` / `INSTANCE_PUBLICS`; bash 3.2-safe),
  rejecting bad rows, reserved/duplicate names and port clashes.

## 4. Host-only provisioning script
- [x] 4.1 Add `deploy/server/provision.sh <name> <server_id> [admin]`: create the
  `vyajena-<name>` user, `/var/lib/vyajena-<name>` (0700) and `/etc/vyajena/<name>/`,
  render + install config, enable + start `vyajena@<name>.service`. It assigns and
  records the instance's relay port and PRINTS the owner-run relay steps (relay
  wiring touches GCP, so it is owner-gated — design D8), rather than running them.
- [x] 4.2 Refuse to set `[review]`; refuse a `server_id` or name already used by a
  local instance; require host access (no network path).
- [ ] 4.3 First start mints the instance's bootstrap invite to an owner-only file
  (existing bootstrap path) — surface its location like `--reset` does. *(box)*
- [x] 4.4 `shellcheck deploy/server/provision.sh` clean.

## 5. Generalise deploy.sh + check.sh
- [x] 5.1 `deploy.sh`: install the template unit; loop enable/restart over the
  `INSTANCES` table (additive — the real/review path is untouched, design D7);
  `--rollback`/`--reset` stay per the existing servers.
- [x] 5.2 `check.sh`: loop `server_checks`, file-mode, listening and lan-closed
  over the instance table; keep the "`[review]` only on the review instance" guard
  (now per-instance too) and add "no two instances share a TLS key".
- [x] 5.3 `shellcheck deploy/server/*.sh` clean.
- [ ] 5.4 `deploy/server/check.sh` passes against a box with ≥ 3 instances
  (real + review + one new). *(box)*

## 6. Docs + spec sync
- [x] 6.1 Update the `server-deployment` README for the instance model (new
  "Server instances" section: provision, deploy, check, the trust boundary).
- [x] 6.2 `openspec validate multi-server-instances --strict` passes.
