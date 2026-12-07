## Why

A server host can carry a small display: a 3.5" SPI panel on its GPIO header
is cheap and common. Without software it shows only the console login prompt,
which is useless without a keyboard. A read-only status screen lets an owner
see at a glance whether the chat server and its tunnel are up, without opening
a laptop and without putting a shell on the desk.

## What Changes

- A status screen on the host's attached LCD: the state of the server's
  services, uptime, CPU temperature, memory and disk use, refreshed every few
  seconds. No login, no shell, no input.
- It replaces the login prompt on the first console (`tty1`). It is a small
  script and a sandboxed systemd unit in `deploy/server/`; no new packages and
  no graphical stack.
- It is optional and off by default: the setting is empty in the committed
  `deploy/server/server.conf`, and an owner turns it on in their own
  `server.conf` outside the repository. With the setting empty, a host is
  exactly as before this change.
- `deploy.sh` installs or removes it and owns the display's overlay line in
  `/boot/firmware/config.txt`, so the host can be rebuilt from the
  repository. Deploy never reboots; it says when a reboot is
  needed.
- `check.sh` verifies it: running and sandboxed when on, absent when off.
- The screen shows no address, port, username, user or message data.
- Touch input is out of scope (a later change may use it to switch pages).

Open decisions resolved: none from `docs/architecture-decisions.md`. `.proto`
files touched: none. No invariant changes.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `server-deployment`: adds requirements for the optional status display, what
  it may show, its sandbox, and its place in install and the hardening check.

## Impact

- `deploy/server/`: new `vyajena-status` script and `vyajena-status.service`;
  changes to `server.conf`, `deploy.sh`, `check.sh`.
- `server/tests/deploy_files.rs`: tests for the new files and settings.
- A host with the setting on: `tty1` shows the status screen instead of a
  login prompt; `/boot/firmware/config.txt` gains a deploy-owned block.
  Deployed only after the owner's sign-off. Every other host: no change.
- No change to `proto/`, `protocol/`, the server binary, `client/`, `bridge/`,
  `app/` or the relay.
