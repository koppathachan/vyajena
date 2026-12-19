## 1. Spec

- [x] 1.1 Modify server-deployment: Hardening check (private, no copy in the
      repository), Status display install and check, Review admin invite hand-off

## 2. Repository

- [x] 2.1 Delete `deploy/server/check.sh`
- [x] 2.2 Drop the parts of `server/tests/server/deploy_files.rs` and
      `push_deploy_files.rs` that read it; keep the other deploy-file assertions
- [x] 2.3 Point scripts, config comments and `server/src/push/config.rs` to the
      private hardening check
- [x] 2.4 Update `README.md`, `CLAUDE.md`, `docs/architecture-decisions.md` and the
      open changes
