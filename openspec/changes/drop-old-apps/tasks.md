## 1. Contract and shared rules

- [x] 1.1 Proto comments: what only an old app left empty; regenerate with `cargo run -p pbgen`.
- [x] 1.2 `protocol/`: `OLDEST_SUPPORTED_APP`; only version 8; the `server_knows_*` functions and the two per-frame minimums go. Tests: `wire-transport/oldest-supported-app`, `wire-transport/protocol-version-negotiation`.

## 2. Server

- [x] 2.1 The stream refuses every version but 8; `PresenceUpdate` and `MembershipUpkeep` go to every stream. Tests: `wire-transport/protocol-version-negotiation`, `presence/broadcasting-a-status-change`.
- [x] 2.2 Startup warning for a minimum that is unset or below the oldest supported app. Test: `wire-transport/oldest-supported-app`.
- [x] 2.3 `Admin.CreateInvite` without a code and authorization is refused. Tests: `invite-proof/invites-are-authorized-by-an-admin-s-device`, `device-identity/at-most-one-pending-invite-per-username`.

## 3. Core

- [x] 3.1 The four "server knows" flags, their errors and the answers for missing calls go.
- [x] 3.2 A link approval without the identity key is refused. Test: `device-identity/link-approval-carries-the-keys`.
- [x] 3.3 End to end: a lobby with an outdated device is safe, and the device comes back by updating. Test: `group-membership/an-outdated-device-keeps-its-place`.

## 4. Bridge and app

- [x] 4.1 The bridge loses the two calls and three error kinds; regenerate the bindings.
- [x] 4.2 "New DM", "New group" and Message are always offered. Tests: `app-ui/create-affordance`, `app-ui/open-a-dm`, `app-ui/contact-tap`.

## 5. Finish

- [x] 5.1 `docs/architecture-decisions.md`.
- [x] 5.2 All checks of `CLAUDE.md` pass.

## 6. Waiting for the owner (not part of this pull request)

- [ ] 6.1 Decide D3. With A nothing is built; the earlier listing is a small extra.
- [ ] 6.2 Raise the minimum to 1.21.0 on every server once both stores serve it (D5).
- [ ] 6.3 Only then release and deploy the server and the app that carry this change.
