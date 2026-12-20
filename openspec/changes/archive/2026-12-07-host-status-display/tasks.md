## 1. Spike: sandbox against systemctl and the tty

- [x] 1.1 With the owner's yes, try the D2 sandbox on the host as a transient
      unit (`systemd-run`, nothing installed): `systemctl is-active`, reads of
      `/proc/uptime`, `/proc/meminfo`, the thermal file and `df`, and text on
      `tty1`. Record in `design.md` D2 which sandbox lines had to be relaxed.

## 2. Status script and unit

- [x] 2.1 `deploy/server/vyajena-status`: the POSIX `sh` loop of D2 and D5;
      `shellcheck` clean.
- [x] 2.2 `deploy/server/vyajena-status.service`: `tty1` output, no input,
      `Conflicts=getty@tty1.service`, the sandbox settled in 1.1, `Restart=always`.
- [x] 2.3 Tests in `server/tests/deploy_files.rs`
      (`// spec: server-deployment/status-display-sandbox`,
      `// spec: server-deployment/status-display-shows-no-private-detail`):
      the unit's sandbox lines, no network, no path under `/var/lib/vyajena`;
      the script run against a fake `/proc` and cgroup tree prints the expected
      lines and no address, port or username.

## 3. Setting and deploy

- [x] 3.1 `STATUS_DISPLAY` in `deploy/server/server.conf`, documented, empty
      by default; an owner's own `server.conf` outside the repository is read
      after it; an unknown value stops deploy by name.
- [x] 3.2 `deploy.sh`: install or remove the script and unit, stop or restore
      `getty@tty1`, manage the marked block in `/boot/firmware/config.txt`
      (copy of the old file, replace the hand-added line, "reboot needed" message, never
      reboot).
- [x] 3.3 Tests (`// spec: server-deployment/optional-status-display`,
      `// spec: server-deployment/status-display-install-and-check`): the block
      edit on sample boot configs (add, replace, remove, other lines
      untouched), on and off.

## 4. Check

- [x] 4.1 `check.sh`: the `status-display` group of D6, on and off.
- [x] 4.2 Tests (`// spec: server-deployment/status-display-install-and-check`):
      the check names the status display when the unit is stopped, and when it
      is present with the setting empty.

## 5. Docs and verify

- [x] 5.1 README and `CLAUDE.md` layout: the new files and the setting.
- [x] 5.2 `shellcheck deploy/server/*.sh deploy/relay/*.sh deploy/server/vyajena-status`,
      `cargo test -p server --test deploy_files`, clippy, `cargo fmt --check`,
      `openspec validate host-status-display --strict`.
- [ ] 5.3 After the owner's sign-off: deploy to the host, `check.sh` passes,
      the owner confirms the screen.
