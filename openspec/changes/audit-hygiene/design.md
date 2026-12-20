## Context

A read-only audit of `main` (#199, #200, #201) listed findings for three areas:
server risk, leaks in a public repository, and the test-pyramid policy. The owner
asked to fix the `main`-side ones in one change. Git history is not rewritten.

## Decisions

### D1. The exit trap owns the staging folder

`deploy.sh` and `provision.sh` already close the SSH session in an `EXIT` trap. A
global `REMOTE_STAGING` names the server's staging folder from `mktemp -d` until the
normal `rm -rf`; `close_session` removes it first if it is still set. The folder
holds the push keys, the tunnel token and the configs, so a `die` between the two
no longer leaves them in `/tmp`.

### D2. refereed.toml is `0640 root:refereed`

The owner pastes a first-run invite into it. Only root (who edits it) and the
service's group need to read it. `useradd` gets `--user-group` so the group exists
on every host.

### D3. Narrowing the deploy login's sudo is a separate change

Deploy runs `sudo bash -s` with whole function bodies and `harden.sh` from a staging
folder the login user can write, so any sudoers rule deploy still works with is
root-equivalent. Real narrowing needs a root-owned installer with fixed verbs and a
lockout-safe rollout. That is a redesign and goes to its own change.

### D4. Test moves follow the test pyramid

Rules that a pure function decides are tested on that function; one slow test per
flow stays. Sleeps that only wait for nothing to happen are replaced by waiting for
a definite state, then checking.

## Risks / Trade-offs

- [The trap's `rm -rf` runs over the closing session] → `rm -rf --` on the exact
  `mktemp` path, errors ignored, before the control master exits.
