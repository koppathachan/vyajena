# Tasks — multi-server-instances

Deploy/config only. No `proto/`, `protocol/`, `server/` or `client/` code change.
Verifiable here: `shellcheck`, unit-file lint, config rendering. NOT verifiable here:
a live `check.sh`/`deploy.sh` run (needs the host) — those tasks are ticked only after
a box run.

## 1. Instance systemd template
- [ ] 1.1 Add `deploy/server/vyajena@.service` with the full sandbox from
  `vyajena.service`, `%i`-parameterised: `--config /etc/vyajena/%i/config.toml`
  (and `--push /etc/vyajena/%i/push.toml` when present), `StateDirectory=vyajena-%i`,
  `User=vyajena-%i`.
- [ ] 1.2 Reconcile `vyajena.service` and `vyajena-review.service` to identical
  directives (or replace them with `vyajena@<name>` instances), keeping current
  paths/users so the live servers do not move.
- [ ] 1.3 `systemd-analyze security vyajena@.service` exposure ≤ 1.5 (the `check.sh`
  cap). *(box)*

## 2. Per-instance layout + config
- [ ] 2.1 `config.toml` template already parameterises `server_id`, ports, paths —
  confirm it renders per-instance to `/etc/vyajena/<name>/config.toml`,
  `database_path=/var/lib/vyajena-<name>/server.sqlite`,
  `key_dir=/var/lib/vyajena-<name>/keys`.
- [ ] 2.2 Keep the live real instance at `/etc/vyajena/config.toml` on its current
  `vyajena.service` unit (design D2); the `vyajena@real` alias is deferred, so no path
  move for the live server.

## 3. network.conf instance table
- [ ] 3.1 Replace the fixed `REVIEW_SERVER_PORT` scheme with an instance table in
  `deploy/network.conf.example` (name → loopback port, relay public port, tunnel
  port), preserving "no real addresses/ports in the repo".
- [ ] 3.2 `deploy/network.sh` parses the table into an iterable list.

## 4. Host-only provisioning script
- [ ] 4.1 Add `deploy/server/provision.sh <name> <server_id>`: create the
  `vyajena-<name>` user, `/var/lib/vyajena-<name>` (0700) and `/etc/vyajena/<name>/`,
  render + install config, enable `vyajena@<name>.service`, drive `deploy/relay/` for
  the instance's port/tunnel.
- [ ] 4.2 Refuse to set `[review]`; refuse a `server_id` or name already used by a
  local instance; require host access (no network path).
- [ ] 4.3 First start mints the instance's bootstrap invite to an owner-only file
  (existing bootstrap path) — surface its location like `--reset` does. *(box)*
- [ ] 4.4 `shellcheck deploy/server/provision.sh` clean.

## 5. Generalise deploy.sh + check.sh
- [ ] 5.1 `deploy.sh`: install the template unit; loop install/enable/restart over the
  instance table instead of the two hard-coded names; keep `--rollback`/`--reset`
  per-instance.
- [ ] 5.2 `check.sh`: loop `server_checks`, file-mode, listening, pin and
  lan-closed checks over the instance table; keep the "`[review]` only on the review
  instance" and "no two instances share a TLS key" guards.
- [ ] 5.3 `shellcheck deploy/server/*.sh` clean.
- [ ] 5.4 `deploy/server/check.sh` passes against a box with ≥ 3 instances
  (real + review + one new). *(box)*

## 6. Docs + spec sync
- [ ] 6.1 Update the `server-deployment` README/notes for the instance model.
- [ ] 6.2 `openspec validate multi-server-instances --strict` passes.
