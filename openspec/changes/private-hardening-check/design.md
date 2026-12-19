## Context

`deploy/server/check.sh` was the server's hardening check, kept in the repository and
covered by CI tests that asserted the names of its individual checks. The repository
is public.

## Decisions

### D1: The hardening check leaves the repository

Host hardening details don't belong in a public repo. A committed check is a list of
what the host defends and how, which helps an attacker more than it helps anyone
reading the code. The owner decided to remove it fully; the check lives only in
`~/.vyajena-relay/check.sh`, the private settings folder that already holds the
deployment's addresses and secrets.

The spec is corrected first: the Hardening check requirement now says the check is
private and the repository holds no copy, and drops the scenarios that named host
settings. Requirements that said "`deploy/server/check.sh` fails" now say "the private
hardening check fails".

### D2: Tests keep only what the repository still holds

Tests that only asserted the contents of `check.sh` are deleted. Tests that also
checked other deploy files (units, templates, `deploy.sh`, `rotation.sh`,
`network.sh`) keep those assertions. CI can no longer verify the check itself; the
owner runs it after every deploy, as before.

## Risks / Trade-offs

- [The private check can drift from the deploy files with no CI test] → The owner
  runs it after each deploy and it fails by name; a drift shows up there.
- [A new machine lacks the check] → It is restored with the rest of
  `~/.vyajena-relay/`.
