## Why

A deployment stores its state unencrypted. Someone who steals the host, or
just pulls its disks, reads the server's TLS key, the tunnel and push
credentials, and the list of users and groups, and can impersonate the server.
With this change an owner can make a stolen host useless: after any reboot it
stays locked until the owner enters a passphrase, on the host's touchscreen or
over SSH.

## What Changes

- The server's state, its secrets and the blob store live on encrypted volumes
  (LUKS2). The operating system stays unencrypted, so the host always boots and
  stays reachable over SSH on the home network.
- After every boot the host is **locked**: no chat service, no tunnel, nothing
  listening but SSH. It unlocks only with the owner's passphrase.
- Two ways to unlock, one passphrase:
  - on the host's LCD, with an on-screen keyboard (`unl0kr`);
  - over SSH from the home network (the fallback).
- The services cannot start on a locked host, so they can never create a fresh
  empty database beside the real one.
- `deploy.sh` sets it up and migrates the existing data (backup first),
  The private hardening check verifies it, `backup.sh` and `deploy.sh` stop by name on a locked
  host. It is optional and off by default: the setting is empty in the
  committed `server.conf`, and an owner turns it on in their own `server.conf`
  outside the repository; empty leaves a host as today.
- Touch calibration for the LCD keyboard is part of the setup.
- **BREAKING (operations)**: the server no longer comes back by itself after a
  power cut or reboot. Chat is down until the owner unlocks it, at home.
- **BREAKING (operations)**: a lost passphrase and lost recovery key lose the
  server's data; the Mac backup is then the only way back.
- New packages on the host: `cryptsetup` and `unl0kr`, both from Debian.
- Throughput must not suffer: the change is accepted only if measured disk
  throughput through the encryption stays close to the raw disks' (design D8).

Open decisions resolved: none from `docs/architecture-decisions.md`. `.proto`
files touched: none. No invariant changes: the server still sees ciphertext
only; this protects what it stores from someone holding the hardware.

## Capabilities

### New Capabilities

- `host-encryption`: encrypted storage for the server's state, secrets and
  blobs; the locked state; unlocking on the LCD and over SSH; the passphrase
  and recovery key; the throughput floor; setup, migration and checks.

### Modified Capabilities

- `server-deployment`: "Blob store deployment" — with encryption on, the unlock
  step, not the owner's auto-mount, provides the blob-store path.

## Impact

- `deploy/server/`: new unlock units and scripts, a touch-calibration rule,
  changes to `server.conf`, `deploy.sh`, the private hardening check, `backup.sh`, `harden.sh`
  and the service units (they start only when unlocked).
- `server/tests/deploy_files.rs`: tests for the new files and settings.
- A host that turns it on: a one-time migration that moves the live database,
  keys, secrets and blobs onto encrypted volumes and reformats the blob
  store's drive. Done only after a backup and the owner's sign-off.
- The owner: chooses and types the passphrase themselves, keeps a recovery key
  offline, and unlocks after every reboot.
- Relation to `host-status-display`: both use the LCD's first console. Locked,
  it shows the unlock keyboard; unlocked, the status screen.
- No change to `proto/`, `protocol/`, the server binary, `client/`, `bridge/`,
  `app/` or the relay.
