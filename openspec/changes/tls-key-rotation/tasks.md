## 1. Proto and shared rules

- [x] 1.1 `devices.proto`: `AuthenticateRequest.tls_rotation_authority_sha256`;
      `admin.proto`: `InvitePayload.tls_rotation_authority`; `buf lint`,
      `buf breaking`, `cargo run -p pbgen`.
- [x] 1.2 `protocol::wire_transport`: the statement (encoding, signing label,
      verify, chain walk), the certificate extension ids, limits. Keep the
      check free of client-only types so the server reuses it when a
      federation link follows a peer's rotation (design D9; section 7).
- [x] 1.3 Tests in `protocol/tests/` (`// spec: wire-transport/tls-key-rotation`,
      `// spec: wire-transport/rotation-authority`): valid statement, wrong
      server id, wrong signer, sequence not higher, key hash mismatch, a chain
      that changes the authority, malformed bytes.

## 2. Server

- [x] 2.1 Key folder: authority public key and statements beside the keys;
      start-up verification; the two certificate extensions.
- [x] 2.2 Per-device record of the reported authority (migration), set in
      `Devices.Authenticate`.
- [x] 2.2b Invites and the bootstrap invite carry the authority's public key
      when the key folder holds one.
- [x] 2.3 `rotate-tls status | prepare | commit`: host-only, atomic swap, old
      private key removed.
- [x] 2.4 Tests in `server/tests/`
      (`// spec: server-runtime/rotation-statement-in-the-certificate`,
      `// spec: server-runtime/rotation-commands`,
      `// spec: server-runtime/first-start`,
      `// spec: device-identity/invites`,
      `// spec: wire-transport/rotation-readiness-report`).

## 3. Core

- [x] 3.1 Migration: authority and sequence beside `tls_pin`.
- [x] 3.2 Verifier: the D5 rule; store only after the handshake completes;
      learn the authority on a pinned connection when none is held.
- [x] 3.2b Invite and link-approval payloads: read the authority and store it
      with the pin; an approving device writes the one it holds.
- [x] 3.3 Send the held authority's hash in `AuthenticateRequest`.
- [x] 3.4 Tests in `client/tests/` against the real server
      (`// spec: wire-transport/tls-key-rotation`,
      `// spec: wire-transport/rotation-authority`,
      `// spec: wire-transport/grpc-over-http-2-and-pinned-tls-on-tcp-443`):
      a device follows one rotation and keeps its messages; a device offline
      across two rotations; an old key replayed; a statement from another
      signer; a device with no authority refuses; a queued message is
      delivered after the rotation; a device joined by invite, and one joined
      by link approval, follow a rotation that happens before their second
      connection; an invite without the field still joins.

## 4. Deploy

- [x] 4.1 `secrets.sh`: create the authority key once, owner-only, never
      printed; `deploy.sh` installs its public half.
- [x] 4.1b `secrets.sh rotation-key show | verify | restore`: the one-line
      form, terminal only, no echo on paste, the verified marker; `deploy.sh`
      installs the public half only with a matching marker; tests with a
      throwaway folder and a throwaway key.
- [x] 4.2 `deploy.sh --rotate-tls`: pre-change step, gate, prepare, sign, commit,
      restart, verify; refuses when the pre-change step fails or a device is not ready.
- [x] 4.2b `--strand <user>[,<user>...]`: goes ahead only when every not-ready
      device belongs to a named user; prints who must be re-invited.
- [x] 4.3 the private hardening check: the certificate carries the owner's authority; the relay
      presents the server's current key (as today).
- [x] 4.4 Tests in `server/tests/deploy_files.rs`
      (`// spec: server-deployment/rotation-authority-key`,
      `// spec: server-deployment/scripted-tls-key-rotation`).

## 5. Docs and verify

- [x] 5.1 `docs/architecture-decisions.md` (transport: who vouches for a new
      server key), README ("Rotate the TLS key"), `CLAUDE.md`.
- [x] 5.2 `cargo test --workspace`, clippy, `cargo fmt --check`, `buf lint`,
      `shellcheck`, `openspec validate tls-key-rotation --strict`.

## 6. Roll out (after the owner's sign-off)

- [ ] 6.1 Release server and app with rotation; deploy; the pin is unchanged.
- [ ] 6.1b **Owner, by hand** (the owner ticks it): `secrets.sh rotation-key
      show`, store the line in the password manager, `secrets.sh rotation-key
      verify`; deploy again; the private hardening check passes. Replace the review server's
      invite in the store review forms.
- [ ] 6.1c **Owner**: check `rotate-tls status`; ask the users it lists as
      not ready to update and open the app, until every active device is
      ready.
- [ ] 6.2 When `rotate-tls status` is clean and the owner chooses: rotate;
      every device reconnects without re-joining and keeps its history.

## 7. Federation links follow a peer's rotation (moved from `server-federation`)

The link code is on main (#148, #151) but dormant: federation is parked until a
second real server exists. Built with the rest of this change (design D9, D10).

- [x] 7.1 Proto: `LinkHello.rotation_authority_sha256` (the authority this side
      holds for the peer); `buf lint`, `buf breaking`, `cargo run -p pbgen`.
- [x] 7.2 Config: optional `peer_rotation_authority` on `[[federation_link]]`.
- [x] 7.3 Migration: per-link followed pin and sequence; dial and accept sides
      verify a rotated peer key with the `protocol::wire_transport` statement
      check and store it.
- [x] 7.4 Readiness gate: count a link whose peer has not reported this server's
      authority as not ready; the override can name a peer `server_id`.
- [x] 7.5 Tests `// spec: server-federation/a-link-follows-the-peers-tls-key-rotation`:
      follow with no operator action, old key replayed, link without authority,
      gate.
