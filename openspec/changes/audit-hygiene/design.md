## Context

A read-only audit of `main` listed findings for three areas: server risk, leaks in a
public repository, and the test-pyramid policy. The owner asked to fix the
`main`-side ones in one change. Git history is not rewritten.

## Decisions

### D1. Private ops tooling leaves the repository

Deployment, host hardening and relay operations are private to the owner and are
no longer in the repository; their hardening fixes happen there. What anyone needs
to build or run the code locally stays, under `tools/`. Requirements that only
described private operations leave the current specs; requirements a test still
covers in the binaries stay, worded generically. Archived changes keep their history
except for removed procedure detail.

### D2. Every workflow is pinned

The release workflows were already pinned to commit SHAs; `ci.yml` was not. The pin
check now runs over every workflow file so a new one cannot regress.

### D3. Test moves follow the test pyramid

Rules that a pure function decides are tested on that function; one slow test per
flow stays. Sleeps that only wait for nothing to happen are replaced by waiting for
a definite state, then checking.

## Risks / Trade-offs

- [Tests of the deployment files leave with them] → the owner keeps and runs the
  equivalent checks with the private tooling.
