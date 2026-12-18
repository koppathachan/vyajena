## Context

A deployment's storage, as the deploy scripts lay it out, is unencrypted:

| Where | What |
|---|---|
| The system disk | the OS; `/var/lib/vyajena` (database, TLS and server keys, push credentials); `/var/lib/vyajena-review`; `/etc/vyajena` (configs and the tunnel token) |
| The blob store's drive, when one is configured | encrypted picture and video blobs |
| Swap | whatever the OS sets up, which may include a swap file on the system disk |

The threat: the host, or its disks, is stolen. Message contents are already
safe (the server holds ciphertext only), but the thief gets the server's
identity, its credentials and its metadata.

The unlock keyboard uses the 3.5" resistive touchscreen of change
`host-status-display`. The requirement from the owner: type the passphrase on
it, with SSH as the fallback, and no noticeable slowdown now or as data grows.

The figures in this design were measured on the reference host: a 4-core ARM host with no AES
instructions and about 2 GB of memory, its system on internal storage and its
blob store on a USB drive, running Debian 13. First readings
(2026-12-04):

| What | Result |
|---|---|
| ChaCha20, one core (OpenSSL) | about 410 MB/s |
| AES-256, one core (OpenSSL) | about 100 MB/s |
| Internal storage raw read | 45 MB/s |
| USB drive raw read | 59 MB/s |

`cryptsetup`, `unl0kr`, `dropbear-initramfs` and `clevis` are all in Debian
13's package repository.

## Goals / Non-Goals

**Goals:**

- A stolen host, card or drive yields no server key, credential, username or
  blob.
- Unlock by passphrase on the LCD, or over SSH.
- The host always boots and is reachable over SSH, locked or not.
- No noticeable cost to chat, picture or video traffic, at any data size.
- Reproducible through `deploy/server/`, verified by the private hardening check.

**Non-Goals:**

- Encrypting the operating system, the server binary or the journal.
- Protection against someone who tampers with the running, unlocked host, or
  who alters the unencrypted OS and waits for the owner to unlock it.
- Unlocking from outside the home network.
- Automatic unlock (network-bound or hardware-bound keys).
- A pattern lock.
- Encrypting the Mac's backups (they rely on the Mac's own disk encryption).

## Decisions

### D1. Encrypt the data, not the whole system

Two LUKS2 volumes; the OS stays plain.

Alternative: encrypt the root filesystem and unlock in the initramfs. Rejected
for now: converting the live system storage means rebuilding it, a mistake leaves the
only host unbootable, and a locked host could not even run SSH without a second
SSH server in the initramfs. Data-only encryption gives the owner's goal with a
host that always boots.

What stays readable to a thief: the OS, package list, the server binary, SSH
host keys, the owner's public SSH key, and the journal (unit names, ids, times;
never content). The journal of a server's very first start holds its
bootstrap invite (server-deployment: Install and upgrade), which is valid for
7 days; task 6.3 confirms it is spent before a host is migrated.

### D2. Layout: a vault file on internal storage and the whole USB partition

```mermaid
flowchart TB
  subgraph INT[Internal storage - root filesystem, plain]
    OS[OS, binaries, units]
    VF[vault file, LUKS2]
  end
  subgraph USB[USB drive]
    BP[partition, LUKS2]
  end
  VF -->|open + mount| V[/vault mount/]
  V --> S1[/var/lib/vyajena/]
  V --> S2[/var/lib/vyajena-review/]
  V --> S3[/etc/vyajena/]
  BP -->|open + mount| B[/blob-store path/]
```

- **Vault**: a fixed-size LUKS2 container file on the root filesystem, mounted
  at one place and bind-mounted onto `/var/lib/vyajena`,
  `/var/lib/vyajena-review` and `/etc/vyajena`, so every config and unit keeps
  its paths. Size 8 GiB (the state is a few megabytes; see Open Questions).
- **Blobs**: the USB drive's partition becomes LUKS2 with ext4 inside, mounted
  at the existing blob path. Deploy owns this mount when encryption is on (spec
  delta in `server-deployment`).

Alternative for the vault: shrink the root partition and add a real one.
Rejected: an offline repartition of the only host. Alternative: keep the state
on the USB drive too. Rejected: the server must still serve text with the drive
absent.

### D3. Cipher and key derivation

- Cipher: Adiantum (`xchacha12,aes-adiantum-plain64`), 4096-byte sectors. The
  reference host has no AES instructions; Adiantum is built for such CPUs.
- Key derivation: argon2id, memory capped at 256 MiB, tuned to about 2 seconds
  on the host, so an unlock fits beside the running system.
- A thief attacks the passphrase offline, limited only by argon2id. On-screen
  typing invites short passphrases; setup requires at least 20 characters
  (about five random words) and says why.

Spike result (task 1.1, 2026-12-05): Adiantum confirmed. `cryptsetup
benchmark` (memory only, MiB/s, encrypt/decrypt): `xchacha12,aes-adiantum`
165/259; `xchacha20,aes-adiantum` 208/210; `aes-xts` 512-bit 83/83. Opening a
volume took 1.96–2.11 s with argon2id at 256 MiB. Disk figures are in D8.

### D4. Locked and unlocked are systemd states

A target, `vyajena-unlocked.target`, stands for "volumes open and mounted".
The four services are wanted by that target, not by `multi-user.target`, and
carry `Requires=`/`After=` on it plus `RequiresMountsFor=` on their paths. A
further guard, `ConditionPathIsMountPoint=`, stops a service starting on the
bare directory under any circumstance: an empty `/var/lib/vyajena` would
otherwise produce a new database, new keys and a new bootstrap invite.

```mermaid
stateDiagram-v2
  [*] --> Locked: boot
  Locked --> Unlocking: passphrase (LCD or SSH)
  Unlocking --> Locked: wrong passphrase
  Unlocking --> Unlocked: volumes open, mounted
  Unlocked --> [*]: shutdown closes volumes
  note right of Locked: only SSH listens
  note right of Unlocked: vyajena, review, egress, tunnel start
```

The tunnel token is in the vault, so a locked host has no tunnel: the relay
has nothing to forward to and exposes nothing.

### D5. One unlock mechanism, two ways in

A root oneshot unit, `vyajena-unlock.service`, asks for the passphrase with
`systemd-ask-password` and pipes the answer to `cryptsetup open` for each
volume (`systemd-cryptsetup` is a separate package and is not on the host; the
spike proved this pipeline instead). The request goes through systemd's
password-agent protocol, and two agents can answer it:

```mermaid
sequenceDiagram
  participant O as Owner
  participant L as LCD agent (unl0kr)
  participant S as SSH agent (owner's terminal)
  participant C as vyajena-unlock.service
  participant T as vyajena-unlocked.target
  Note over C: boot: request passphrase
  alt on the LCD
    O->>L: types passphrase
    L->>C: reply
  else over SSH
    O->>S: runs the unlock command, types passphrase
    S->>C: reply
  end
  C->>C: open vault, reuse passphrase for blob volume
  C->>T: mounts ready
  T->>T: start services
```

- **LCD**: `vyajena-unlock-lcd.service` runs `unl0kr` on the first console and
  hands what was typed to systemd with `systemd-reply-password`. It runs as an
  unprivileged user in the `video` and `input` groups only, with no network,
  no capabilities and no shell.
- **SSH**: `sudo vyajena-unlock`, a small script that runs
  `systemd-tty-ask-password-agent --query`. The passphrase goes from the
  owner's keyboard to systemd; it is never an argument, an environment
  variable or a file.
- The same passphrase opens both volumes: the unit uses `--keyname`,
  `--accept-cached` and `KeyringMode=shared`, without which the second volume
  asks again.

Spike result (task 1.2, 2026-12-05): **pass**, after one boot change.

- The keyboard is portrait, 320×480, and usable with the stylus: the owner
  typed the test string exactly, twice, with no corrections; aimed taps landed
  within about 5 px of the key centres.
- Debian's `unl0kr` (2.0.x) has only the fbdev backend and draws 32-bit
  colour; the panel's framebuffer was 16-bit, so the first attempt showed half
  a garbled keyboard. `video=SPI-1:320x480-32` on the kernel command line
  makes the framebuffer 32-bit and fixes it. The owner chose to keep that
  setting; deploy owns it from now on, next to the overlay block.
- Config that worked: fbdev backend, animations off, `us` layout,
  `breezy-dark` theme, plus D6's calibration.
- It ran correctly as `nobody` with groups `video` and `input`,
  `PrivateNetwork=yes`, an empty capability set and `ProtectSystem=strict`.
- Both agents opened a scratch volume: the LCD reply and the SSH terminal
  agent.
- **Packaging problem**: the Debian package `unl0kr` depends on
  `cryptsetup-initramfs`, which would hook into the host's boot image. It was
  not installed; the trial ran the binary unpacked from the `.deb`.

Shipping `unl0kr` (owner, 2026-12-05): deploy installs only the program, not
the package.

- Its libraries (`libinput10`, `libxkbcommon0`, `libinih1` and their helpers)
  are installed with `apt` and update unattended like the rest of the host.
- Deploy downloads the `unl0kr` package with `apt` (checked against Debian's
  signed index), compares it to the version and SHA-256 pinned in
  `server.conf`, unpacks it and copies the one program to `/usr/local/bin`.
  The package is never registered, so `cryptsetup-initramfs` is never pulled
  in and the boot image is untouched.
- Pinned now: `2.0.3+dfsg-2`, arm64, SHA-256
  `db8be1b6f015804c1c671ad316f43cccf4cdae9a8cb3ef7948554c26dd2ac6bf`.
- The private hardening check fails when the installed program does not match the pin and
  warns, without failing, when Debian offers a newer version.
- Cost: `unl0kr` updates only when the pin is bumped and deployed. It runs
  unprivileged with no network, and its only input is the touchscreen.

Alternatives rejected: building it from source in `build.sh` (a C build with
several dependencies, updates still manual); installing the package as
intended (rebuilds the only host's boot image now and at every kernel
update).

### D6. Touch calibration

Resistive panels need calibrating and this one is rotated 90°. Deploy installs
a udev rule with a libinput calibration matrix for the "ADS7846 Touchscreen"
device, matched by name: its event node moved from `event4` to `event0` across
a reboot. The values are stored in `server.conf` (they are not secret).

Spike result (task 1.3, 2026-12-05, ten taps by the owner): matrix
`1.11102 -0.00229 -0.06099 -0.00687 1.09751 -0.05530`. Raw range 0–4095;
observed X 408–3708, Y 356–3796. Axes are neither swapped nor inverted (the
driver handles the rotation). Residual error: mean 3.1 px, max 4.6 px.

### D7. Passphrase, recovery key, headers

- The owner types the passphrase at setup, on the host's own prompt over SSH.
  No script or assistant sees it.
- Each volume gets a second key slot with a long random recovery key, shown
  once for the owner to keep offline.
- LUKS headers are backed up to `~/.vyajena-relay/` (owner-only). A header
  without the passphrase opens nothing.
- Changing the passphrase is one documented command the owner runs.

### D8. Performance: a measured floor, and why growth does not matter

The owner's condition: chatting, texting and sending videos must not degrade
noticeably, including as data grows over the years.

- Disk encryption works block by block. Its cost depends on the bytes read or
  written at that moment, never on how much the volume holds. A 500 GB blob
  store encrypts a video exactly as fast as a nearly empty one.
- The cipher is faster than both disks (Context), so the disks stay the limit;
  and the home internet uplink is far below either.
- Text messages are a few kilobytes to a small database: unmeasurable.
- The unlock time is fixed by argon2id, not by data size.

Spike result (task 1.1, 2026-12-05; scratch files, medians, MB/s
write/read):

| Disk | Plain | Adiantum | AES-XTS |
|---|---|---|---|
| Internal storage | 25.7 / 39.5 | 23.7 / 36.5 (92% / 92%) | 21.1 / 34.5 |
| USB drive, sustained | 13.2 / 71.5 | 19.0 / 60.8 (145% / 85%) | 12.9 / 55.7 |
| USB drive, first seconds | 32 / 150 | — | — |

- CPU during encrypted writes: 4–6% of the four cores with Adiantum, 9–16%
  with AES-XTS.
- Internal storage and the USB drive at its sustained speed clear the 75% floor.
- The USB drive is faster for its first seconds (about 32 write, 150 read) and
  then slows by itself. Against that burst, Adiantum reads at about 40% and
  writes at about 60%: below the floor as the spec words it. A single video is
  small enough to fall inside the burst, so this is the honest comparison for
  one upload or download; in absolute terms the encrypted 61 MB/s read and
  19 MB/s write remain several times a home internet link.
- Spec corrected (owner, 2026-12-05): the floor was "75% of raw" for every
  volume, which has no single meaning on a drive with a burst. It is now an
  absolute figure for the blob volume, at least 40 MB/s read and 15 MB/s
  write, and stays 75% of raw for the state volume on internal storage, which has
  no burst.
- The trial's USB volume was a file on the drive's filesystem; the real one is
  the partition itself, so the migration's own measurement decides.
- The faster-than-plain write is an artefact of the test path, not a gain.

This is enforced, not assumed (spec: Throughput floor): setup measures each
encrypted volume and stops below the floor; task 5.2 times a
largest-size video upload before and after on the host.

What does grow with data, with or without this change: the database file,
backup time and filesystem housekeeping. This change adds nothing to them.

### D9. No plaintext left behind

- Swap that reaches a plain disk is turned off: a swap file, and a file that
  backs zram's writeback (the host OS sets one up). zram itself, which is
  compressed memory, stays. Otherwise key material could be written to plain
  storage. On the reference host the file had never been written to and memory
  use was about a tenth of what is installed, so nothing is lost in practice;
  under extreme memory pressure the host has less room before the kernel stops
  a process, and the servers are already capped by `MemoryMax`.
- After migration the old plain copies are overwritten and deleted. On flash
  storage overwriting is best-effort; the tunnel token and push credentials are
  therefore rotated after migration (tasks 5.4), and the old ones revoked.
- The TLS key is not changed by this change. It stays, with the residual risk
  recorded under Risks, until it is rotated (change `tls-key-rotation`).

### D10. Opt-in through `server.conf`

`DATA_ENCRYPTION=` (empty) is off, and is what the committed `server.conf`
holds. `DATA_ENCRYPTION=on`, in an owner's own `server.conf` outside the
repository, turns it on. Deploy, backup and check read it. Turning it off again on an encrypted host is not
offered by this change (see Migration Plan, rollback).

### D11. The LCD is shared with the status display

Locked: the first console shows the unlock keyboard. Unlocked: it shows the
status screen of `host-status-display`, or the plain console if that change is
not deployed. The two units conflict, and the unlock unit runs only while the
host is locked.

## Risks / Trade-offs

- [Chat is down after any reboot until the owner unlocks, at home] → accepted
  by the owner; task 2.4 confirms unattended upgrades never reboot the host by
  themselves, and the private hardening check already warns when a reboot is pending.
- [Lost passphrase and recovery key] → data is gone; the Mac backup restores
  users and keys. The recovery key and header backups exist for this.
- [Migration touches the live database and reformats the USB drive] → backup
  first, confirmation by typing the server id, verify before deleting, and a
  rehearsal on a scratch volume (task 1.1).
- [Old plaintext may survive on flash] → D9: rotate what can be rotated. On a
  host migrated from plain storage, the TLS key from before the migration may
  be recoverable from the old medium. A TLS key rotation (change
  `tls-key-rotation`) retires that key with no loss of data; until that change
  exists the only other way is a reset. A host set up with encryption from its
  first start has no such remnant.
- [The OS is plain: someone with the hardware can alter it and return it] →
  out of scope (Non-Goals); the owner should treat a host that went missing
  and came back as compromised.
- [A console password login remains for someone with a keyboard at the host]
  → not a script's job: locking the login account's password is a manual task
  for the owner (task 5.5), since it is their credential.
- [Weak passphrase] → D3: length floor and argon2id; the owner is told an
  offline attack has no retry limit.
- [`unl0kr` depends on a 32-bit framebuffer set on the kernel command line] →
  deploy owns that line and the private hardening check verifies it; SSH unlock is independent
  of the screen.
- [The owner's own auto-mount of the USB drive conflicts with the new mount] →
  the migration removes that entry and the private hardening check verifies it.

## Migration Plan

All steps through `deploy/server/deploy.sh`, on the owner's sign-off:

1. Spikes on scratch volumes; record results here.
2. `backup.sh`; stop on failure. Owner confirms by typing the server id.
3. Install packages; turn off file swap; install units, scripts, udev rule.
4. Create the vault; owner types the passphrase; show the recovery key; back
   up the header. Measure throughput (D8); stop if under the floor.
5. Stop the services. Copy state and secrets into the vault; verify by
   checksum; bind-mount; start; the private hardening check.
6. Copy the blobs aside, encrypt the USB partition, copy them back, verify.
7. Overwrite and delete the plain copies; rotate the tunnel token and push
   credentials.
8. Reboot with the owner present: unlock once on the LCD and once over SSH.

Rollback before step 7: stop, unmount, start the services on the untouched
plain copies. After step 7: restore from the Mac backup onto a plain host with
`DATA_ENCRYPTION=` empty.

## Open Questions

- Vault size: 8 GiB proposed. Larger costs nothing but internal-storage space.
- Should the host tell the owner it is locked and waiting (it cannot push
  while locked)? Not in this change.
- Should the passphrase be required again after a period, or only at boot?
  Proposed: only at boot.
- Retiring the TLS key that once sat on plain storage is left to change
  `tls-key-rotation`, which rotates it without re-joining any device; this
  change does not do it.
