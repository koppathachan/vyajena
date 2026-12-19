## 1. Spikes (on the host, with the owner's yes; scratch volumes only)

- [x] 1.1 Cipher and throughput: `cryptsetup benchmark`; a scratch LUKS2 file
      on internal storage and a scratch file on the USB drive with the D3 cipher;
      compare with raw. Record in `design.md` D3 and D8.
- [x] 1.2 `unl0kr` on the LCD: does the keyboard fit and work with the stylus;
      the password-agent hand-off to `systemd-cryptsetup` on a scratch volume.
      Record in D5; if unusable, stop and ask the owner.
- [x] 1.3 Touch calibration with the owner tapping targets; record the matrix
      in D6.

## 2. Locked/unlocked units

- [ ] 2.1 `vyajena-unlocked.target`, `vyajena-unlock.service` (the D5
      pipeline, `KeyringMode=shared`) and mount units for the vault, its three
      bind mounts and the blob volume.
- [ ] 2.2 The four service units: wanted by the target, `Requires=`/`After=`,
      `RequiresMountsFor=`, `ConditionPathIsMountPoint=`; unchanged when
      `DATA_ENCRYPTION` is empty.
- [ ] 2.3 Tests in `server/tests/deploy_files.rs`
      (`// spec: host-encryption/locked-until-unlocked`,
      `// spec: host-encryption/encrypted-storage`): rendered units on and off.
- [ ] 2.4 `harden.sh`: file swap off, the owner's auto-mount entry for the
      drive removed, unattended upgrades never reboot; tests.

## 3. Unlock

- [ ] 3.1 `deploy/server/vyajena-unlock` (SSH) and
      `vyajena-unlock-lcd.service` with its agent script; `shellcheck` clean.
- [ ] 3.2 The udev calibration rule from `server.conf` values, matched by
      device name; the deploy-owned `video=SPI-1:320x480-32` entry in
      `/boot/firmware/cmdline.txt`; `unl0kr` installed per D5 (libraries by
      `apt`, the program from the pinned package, checksum-verified).
- [ ] 3.3 Tests (`// spec: host-encryption/unlock-on-the-touchscreen`,
      `// spec: host-encryption/unlock-over-ssh`,
      `// spec: host-encryption/passphrase-handling`): the LCD unit's sandbox
      and no shell path; no script takes the passphrase as an argument,
      environment variable or file; nothing logs it.

## 4. Deploy, check

- [ ] 4.1 `DATA_ENCRYPTION` and the calibration values in `server.conf`,
      documented.
- [ ] 4.2 `deploy.sh`: setup and migration of the Migration Plan (pre-change step first,
      confirm by server id, throughput gate, verify before delete, header
      backup); refuse a locked host.
- [ ] 4.3 `server snapshot`: refuse a locked host by name.
- [ ] 4.4 the private hardening check: the `host-encryption` group (LUKS2 and cipher, protected
      paths on encrypted volumes, services bound to the target, file swap off,
      locked reported by name, `unl0kr` matches its pin, newer version warned).
- [ ] 4.5 Tests (`// spec: host-encryption/setup-migration-and-check`,
      `// spec: host-encryption/throughput-floor`,
      `// spec: server-deployment/blob-store-deployment`): the script paths
      against fake hosts, including a failing pre-change step and a locked host.

## 5. Migrate a host (after its owner's sign-off)

- [ ] 5.1 Time a largest-size video upload and note the result.
- [ ] 5.2 Run the migration; owner sets the passphrase and stores the recovery
      key; the private hardening check passes; repeat the upload, within 10% of 5.1.
- [ ] 5.3 Reboot with the owner present: unlock on the LCD, reboot, unlock over
      SSH; the TLS pin is unchanged and devices reconnect without re-joining.
- [ ] 5.4 Rotate the tunnel token and the push credentials; revoke the old.
- [ ] 5.5 **Owner, by hand** (no script does this; the owner ticks it): lock
      the password of the host's login account, so no console offers a
      password login to someone with a keyboard. Over SSH:
      `sudo passwd -l <login user>`, then confirm a new SSH session and `sudo`
      still work. Undo with `sudo passwd -u <login user>`.

## 6. Docs and verify

- [ ] 6.1 README: "After a reboot: unlock", changing the passphrase, using the
      recovery key, what a thief still gets. `CLAUDE.md`: the new files and the
      locked-host rule.
- [ ] 6.2 `docs/architecture-decisions.md`: the server's storage is encrypted
      at rest on the host; what that does and does not cover.
- [ ] 6.3 Confirm the first-start bootstrap invite in the journal is spent.
- [ ] 6.4 `shellcheck deploy/server/*.sh deploy/relay/*.sh`,
      `cargo test -p server --test deploy_files`, clippy, `cargo fmt --check`,
      `openspec validate host-data-encryption --strict`.
