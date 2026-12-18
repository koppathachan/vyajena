## Why

The real server's host also runs `winter-blooms`, which the owner keeps (2026-12-18). It
listens on loopback ports. Host hardening allows only SSH and the vyajena servers, so
`check.sh` fails `listening` on that host forever, and a check that always fails hides
real failures. That check had also been reading nothing at all since #149 dropped the
line that fills `$listeners`; that line is restored in the same PR.

## What Changes

- `deploy/network.conf.example` and `deploy/network.sh`: an optional
  `LOOPBACK_NEIGHBOURS`, the process names of programs that share the host. It is
  validated as plain names and is empty by default. Real names stay in the owner's
  `~/.vyajena-relay/network.conf`.
- `deploy/server/check.sh`: `listening` accepts a listed program's TCP sockets on
  `127.0.0.1` only. A listed program on any other address, and any unlisted program,
  still fails.

## Capabilities

### Modified Capabilities
- `server-deployment`: Host hardening allows named loopback-only neighbours.

## Impact

Deploy scripts only, plus one deploy-file test. Nothing on the server changes.
