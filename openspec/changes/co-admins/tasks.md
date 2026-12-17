# Tasks: co-admins

Ready to build after `tls-key-rotation` (owner, 2026-12-17). Proto first. Touches
`proto/`, `protocol/`, `server/`, `client/`, `bridge/`, `app/`. No deploy step.

## 1. Proto
- [ ] 1.1 `admin.proto`: add `PromoteServerAdmin`, `DemoteServerAdmin` and
  `ListAdmins`. `ListAdmins` returns the owner and the server-admin set.
- [ ] 1.2 `protocol/src/wire_transport.rs`: `PROTOCOL_VERSION` 6 and its doc line.
- [ ] 1.3 Regenerate stubs: `cargo run -p pbgen`.

## 2. protocol/ (the shared rule)
- [ ] 2.1 `group_membership.rs`:
  - Make `admin_extension_data(&[user_id])` write sorted user ids joined by newlines.
  - Add `parse_admin_set`, which rejects an empty set, duplicates and unsorted input.
  - Add `ADMIN_SET_EXTENSION_TYPE = 0xF0A6`.
- [ ] 2.2 Derive the committer's admin flag from the group's parsed set. Keep the
  structure of `check_commit_authority`.
- [ ] 2.3 Tests:
  - `// spec: group-membership/commit-authority`: co-admin accepted, demoted admin
    rejected.
  - `// spec: admin-roles/group-admin-set-in-the-group-context`.
  - A one-id set encodes exactly as today's bytes.

## 3. Server
- [ ] 3.1 Add a `server_admins` table and migration. `admin_username` stays the owner,
  and the owner is implicitly in the set.
- [ ] 3.2 `auth/mod.rs` and `membership/group.rs`: decide commit authority from each
  group's own `0xF0A1`, not from `username == admin_username`.
- [ ] 3.3 `PromoteServerAdmin` and `DemoteServerAdmin`:
  - Only the owner may call them.
  - Neither makes a group commit.
  - Refuse to demote the owner.
- [ ] 3.4 Gates:
  - Any server-admin: `CreateInvite`, `ListInvites`, `RevokeInvite`,
    `CreateNamedGroup` and `RemoveUser`.
  - The owner only: `CreateGroup` and `CreateChannelsGroup`.
  - Any group-admin of that group: `CloseGroup`.
- [ ] 3.5 Enforce the `0xF0A6` gate (design D9):
  - Record per KeyPackage whether it lists `0xF0A6`.
  - Reject a commit that leaves more than one admin while a leaf lacks `0xF0A6`.
  - Reject an Add of a leaf without `0xF0A6` to a multi-admin group.
  - Reject an empty or unparseable `0xF0A1`.
- [ ] 3.6 Keep `RemoveUser` on the external-sender Remove. `PutAttestation` stays
  owner-signed.
- [ ] 3.7 Tests:
  - `// spec: admin-roles/*`: server-admin promote makes no commit; a non-owner cannot
    promote; the owner cannot be demoted; groups stay member-private; the version gate.
  - `// spec: multi-group/named-group-creation`: a co-server-admin creates a group.

## 4. Client
- [ ] 4.1 Engine authority check uses the group's set (both sides check).
- [ ] 4.2 List `0xF0A6` in KeyPackage capabilities, and upload fresh KeyPackages once
  after upgrade.
- [ ] 4.3 Commit an admin-set change: a GroupContextExtensions commit in one group.
- [ ] 4.4 Tests: `// spec: admin-roles/*` end to end against the real server.

## 5. Bridge and app
- [ ] 5.1 Bridge: promote and demote a group-admin, promote and demote a server-admin,
  list admins. Then regenerate: `cd app && flutter_rust_bridge_codegen generate`.
- [ ] 5.2 App: manage co-admins where the group admin UI lives. The owner gets a
  server-admin screen that offers "also make lobby admin" (design D12). When an old
  leaf blocks a promotion, show "update the app".
- [ ] 5.3 App: the logout guard lets the owner's identity device log out when the
  lobby has another admin (design D11). Test it with
  `// spec: app-ui/log-out-this-device`.

## 6. Validation
- [ ] 6.1 Run `cargo test --workspace`,
  `cargo clippy --workspace --all-targets -- -D warnings`, `buf lint`,
  `buf breaking` and `cd app && flutter test`.
- [ ] 6.2 `openspec validate co-admins --strict` passes.
