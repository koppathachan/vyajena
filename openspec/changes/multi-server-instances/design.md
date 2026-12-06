## Context

Today the host runs exactly two hand-wired instances: the real server
(`vyajena.service`, user `vyajena`, `/var/lib/vyajena`) and the review server
(`vyajena-review.service`, user `vyajena-review`, `/var/lib/vyajena-review`).
`deploy.sh` and `check.sh` enumerate these two by name throughout, and `network.conf`
carries fixed `SERVER_PORT`, `REVIEW_SERVER_PORT`, `EGRESS_PORT`. The server binary
already takes `--config <file>` and bakes `server_id`/keys/DB per config, so **a third
instance is a packaging problem, not a code problem** (the review server proves it).

The goal: let the host provision an arbitrary named instance (e.g. `friend`) so a
friend can be its sole admin — the prerequisite for `server-federation`.

## Goals / Non-Goals

**Goals:**
- A templated `vyajena@<name>.service` replacing per-instance hand-wired units.
- Per-instance config/data/key/user layout under `/etc/vyajena/<name>` and
  `/var/lib/vyajena-<name>`.
- A host-only `provision.sh <name>` that creates all of the above and the relay
  port/tunnel, with no network path.
- `check.sh` generalised to iterate every configured instance.
- The one-box-one-host-trust-domain boundary documented.

**Non-Goals:**
- No server/`client`/`protocol` code change; no `.proto` change.
- No federation (separate change `server-federation`).
- No multi-box, and no mutual-distrust tenancy (that is separate boxes + federation).
- Not auto-migrating the existing real/review instances to new names — they keep their
  current unit names and paths; the template is additive.

## Decisions

- **D1 — Instance key = a short name, state at `/var/lib/vyajena-<name>`.** Mirrors the
  existing `vyajena` / `vyajena-review` convention rather than inventing a new root, so
  the first instance can stay `vyajena` and the review instance stays `vyajena-review`;
  new instances are `vyajena-<name>`. Alternative (one `/var/lib/vyajena/<name>` tree)
  rejected: it would break the existing StateDirectory sandbox and the review model.
- **D2 — Config per instance in `/etc/vyajena/<name>/config.toml`.** The template's
  `%i` selects the directory. The existing real instance SHALL keep its current
  `/etc/vyajena/config.toml` and `vyajena.service` unit as-is (resolved 2026-12-06,
  owner): the live server never moves. The `vyajena@real` alias is explicitly **deferred**
  to a later cleanup — the template is additive and the real instance stays on its
  hand-wired unit until then. New instances use `/etc/vyajena/<name>/config.toml`.
- **D3 — `vyajena@.service` is the single source of sandbox truth.** The existing
  `vyajena.service` / `vyajena-review.service` are reconciled to the template's content
  (same directives) so `systemd-analyze security` exposure stays ≤ the current 1.5 cap.
- **D4 — Instances declared in `network.conf` as a list.** Replace the fixed
  `REVIEW_SERVER_PORT` style with an instance table (name → loopback port, relay
  public port, tunnel). `check.sh`/`deploy.sh` loop over it. Keeps all real
  addresses/ports out of the repo, as today.
- **D5 — Provisioning is a new `deploy/server/provision.sh <name>`**, not a server
  subcommand (the binary acts on an existing DB/config; standing up the box/unit/relay
  is deploy orchestration). It refuses to set `[review]` and refuses a name clash.
- **D6 — `server_id` per instance is operator-chosen** (globally unique by DNS
  convention, per exploration OQ-D1); provisioning requires it as an argument and
  rejects a value already used by another local instance.

## Risks / Trade-offs

- [The live real server runs on the current unit/paths] → the template is additive and
  reconciles the existing units to identical directives; no move of `/var/lib/vyajena`
  or `/etc/vyajena/config.toml`. Verified by `check.sh` exposure + file-mode checks.
- [`check.sh`/`deploy.sh` are large and tightly coupled to the two names] →
  generalisation is a real refactor; it SHALL be verified by `shellcheck` and a
  `check.sh` run against a box before the existing instances are touched. Cannot be
  fully validated in this worktree (no host); box testing is required before deploy.
- [Port-per-instance does not scale to large N] → acceptable: a Pi hosts a handful of
  instances; the relay routes by port. Many-instance demux is out of scope.
- [A new instance's relay tunnel needs a relay-side port + token] → provisioning drives
  `deploy/relay/` tooling; relay changes remain host-only on the relay box.

## Migration Plan

1. Add `vyajena@.service` template; reconcile `vyajena.service`/`vyajena-review.service`
   to its directives (no behaviour change; confirm with `check.sh`).
2. Add the instance table to `network.conf.example`; make `deploy.sh`/`check.sh` loop.
3. Add `provision.sh <name> <server_id>`.
4. No data migration: existing instances keep their names, paths, keys and pins.
   Rollback = revert the deploy scripts; the live instances are untouched throughout.

## Open Questions

None open. Resolved 2026-12-06 (owner): keep the live real instance on
`/etc/vyajena/config.toml` + `vyajena.service` as-is; defer the `vyajena@real` alias to a
later cleanup (D2).
