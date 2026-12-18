## MODIFIED Requirements

### Requirement: Host hardening
The server SHALL allow SSH only with keys and SHALL refuse root logins. nftables SHALL
drop all inbound traffic except replies and SSH from the home network's subnet;
the servers' ports SHALL NOT be reachable from any network. The server SHALL install
security updates unattended and SHALL listen on nothing but SSH, the two
servers (the real one and the review server) and the egress proxy on loopback, and the
programs the owner names as sharing the host (`LOOPBACK_NEIGHBOURS` in the deployment's
network settings), each on `127.0.0.1` only.

#### Scenario: Root login
- **WHEN** someone tries `ssh root@<server-address>` with a valid key
- **THEN** the server refuses the login

#### Scenario: Server port from the home network
- **WHEN** a phone on the home Wi-Fi connects to `<server-address>:<server-port>`
- **THEN** nothing answers: the server listens on loopback only and nftables
  drops the packet

#### Scenario: A program sharing the host
- **WHEN** the owner lists `winter-blooms` in `LOOPBACK_NEIGHBOURS` and it listens on
  `127.0.0.1:8080`
- **THEN** the hardening check passes `listening`, and it fails `listening`, naming the
  socket, once `winter-blooms` listens on `0.0.0.0` or the name is not listed
