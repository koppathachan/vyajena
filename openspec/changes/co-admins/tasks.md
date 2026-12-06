# Tasks — co-admins

Proto-first. Touches `proto/`, `protocol/`, `server/`, `client/`. No deploy/box step.

## 1. Proto
- [ ] 1.1 `admin.proto`: `PromoteAdmin`/`DemoteAdmin` (group-admin and server-admin),
  `ListAdmins`; mark server-admin vs group-admin scope.
- [ ] 1.2 Regenerate committed stubs: `cargo run -p pbgen`.

## 2. protocol/ (the shared rule)
- [ ] 2.1 `group_membership.rs`: `admin_extension_data(&[user_id])` → sorted,
  newline-joined set; a parser back to a set.
- [ ] 2.2 `Committer.is_admin` derivation → `admin_set.contains(user)`;
  `check_commit_authority` unchanged in structure.
- [ ] 2.3 Tests: `// spec: group-membership/commit-authority` co-admin accept + demoted
  reject; `// spec: admin-roles/group-admin-set`.

## 3. Server
- [ ] 3.1 Server-admin **set** in the DB + config (replaces the single
  `admin_username` as the server-wide authority; keep single-admin back-compat).
- [ ] 3.2 Bootstrap gates on the owner-admin; promote/demote server-admin = a
  server-state write, **no group commit**.
- [ ] 3.3 `Admin.CreateGroup`/invite minting gated on server-admin; group-admin
  promote = a GCE commit in that group.
- [ ] 3.4 Server-wide `RemoveUser` keeps riding the external-sender Remove.
- [ ] 3.5 Tests `// spec: admin-roles/*` (server-admin promote has no group commit;
  non-owner cannot promote; member-private groups).

## 4. Client
- [ ] 4.1 Engine commit-authority check uses the admin set (both sides check).
- [ ] 4.2 App: show/manage co-admins where the group admin UI lives; server-admin
  surface for the owner-admin. (Coordinate with `app-shell`/`app-ui`.)
- [ ] 4.3 Regenerate bridge bindings if `bridge/src/api/` changes:
  `cd app && flutter_rust_bridge_codegen generate`.

## 5. Validation
- [ ] 5.1 `cargo test --workspace`, `cargo clippy --workspace --all-targets -D warnings`,
  `buf lint`, `buf breaking` as applicable.
- [ ] 5.2 `openspec validate co-admins --strict` passes.
