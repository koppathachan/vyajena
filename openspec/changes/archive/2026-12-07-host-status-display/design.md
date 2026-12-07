## Context

The `piscreen` preset is for a 3.5" 320×480 SPI panel (ILI9486, with an
XPT2046 resistive touch layer) on a Raspberry Pi's GPIO header, on Debian 13
with no desktop. It needs one overlay line in `/boot/firmware/config.txt`:

```
dtoverlay=piscreen,drm,speed=16000000,rotate=90
```

Findings on such a host (2026-12-04):

- The kernel's `ili9486` DRM driver binds to the panel and becomes the console
  framebuffer; the panel then shows the first console's login prompt.
- The touch controller registers as the input device "ADS7846 Touchscreen".
- No extra packages are needed. No graphical stack is installed.

A host is hardened by `harden.sh` and verified by `check.sh`; neither touched
the boot config, SPI, kernel modules or the console before this change. An
overlay line added by hand is outside the repository, so a rebuilt host would
lose it.

## Goals / Non-Goals

**Goals:**

- A glanceable, read-only status screen on the LCD.
- No shell, no login and no input path on the screen.
- Nothing new exposed: no port, no private detail on screen, no access to the
  server's data.
- Reproducible through `deploy.sh`, verified by `check.sh`, off by default.

**Non-Goals:**

- Touch input, pages, graphics, fonts or colour themes.
- Application metrics (users, messages, queues): the screen stays at the
  systemd and host level.
- Alerts or remote monitoring.
- A terminal or on-screen keyboard on the host.

## Decisions

### D1. Text on the console, no graphical stack

The status is drawn as text on `tty1`, which the kernel already renders on the
LCD. The panel is mounted portrait (320×480), so the console is 40 columns by
30 rows (measured, spike D2): enough for four services and five host figures,
one per line.

Alternative: a compositor (`cage`/`labwc`) with a drawn UI. Rejected: hundreds
of MB of packages and a permanent graphical session on a hardened server, for
no gain on a status screen.

### D2. A shell script under a sandboxed systemd unit replaces the getty

`deploy/server/vyajena-status` is a POSIX `sh` script that loops: clear, print,
sleep 5. `vyajena-status.service` runs it with `StandardOutput=tty`,
`TTYPath=/dev/tty1`, `Conflicts=getty@tty1.service` and no `StandardInput`, so
keystrokes on `tty1` go nowhere. Deploy masks `getty@tty1.service` while the
status display is on and unmasks it when it is off: at boot both units would
otherwise be wanted, and systemd would drop one of the two conflicting jobs
without saying which. The unit uses the same sandbox lines as
`vyajena-egress.service`, plus `IPAddressDeny=any` and
`RestrictAddressFamilies=AF_UNIX`.

```mermaid
flowchart LR
  subgraph host
    U[vyajena-status.service<br/>dynamic user, sandboxed] -->|writes text| T[tty1]
    T --> F[fbcon on fb0<br/>ili9486 DRM driver] --> L[3.5in LCD]
    U -.reads.-> S[cgroup.events of each unit]
    U -.reads.-> P[/proc, /sys thermal, df/]
  end
  G[getty@tty1] x--x|Conflicts| U
```

Sources, all readable by an unprivileged user:

| Line | Source |
|---|---|
| Service states | `/sys/fs/cgroup/system.slice/<unit>.service/cgroup.events` (`populated 1` = up) |
| Uptime | `/proc/uptime` |
| CPU temperature | `/sys/class/thermal/thermal_zone0/temp` |
| Memory | `/proc/meminfo` |
| Disk | `df` for `/` and, when configured, the blob-store mount (percent only, no path) |

Alternative: a Rust `status` subcommand of `vyajena-server`. Rejected: it adds
host-display code to the server binary for something a 40-line script does.

Spike result (task 1.1, on the host, 2026-12-05, transient unit): **pass**,
with three changes from the egress sandbox:

- `DeviceAllow=/dev/tty1 w`: with `DevicePolicy=closed` the unit cannot open
  the console (exit 209/STDOUT, EPERM).
- `ProcSubset=all`: `pid` hides `/proc/uptime` and `/proc/meminfo`.
- No `systemctl`: under `DynamicUser` it fails ("Transport endpoint is not
  connected"), because the host has no `libnss-systemd` and D-Bus drops
  dynamic users. Reading each unit's `cgroup.events` works under the full
  sandbox, needs no D-Bus, and keeps `DynamicUser`; the script uses that. A
  static user with `systemctl` was the alternative, rejected as more privilege
  for the same answer.

Everything else is kept, including `PrivateUsers`, `ProtectProc=invisible`,
the system-call filter and `IPAddressDeny=any`. The owner found the text
readable and upright.

### D3. Opt-in through `server.conf`

`STATUS_DISPLAY=` (empty) means off, the default for any host.
`STATUS_DISPLAY=piscreen` turns it on and names the overlay preset; `piscreen`
is the only preset in this change.

The committed `server.conf` leaves it empty: the repository is for any
deployment, most of which have no such panel, and a default of `piscreen`
would take the console and edit the boot config of every host deployed from
it. An owner sets it in their own `server.conf` in the settings folder outside
the repository (`~/.vyajena-relay/`), which `deploy.sh`, `check.sh` and
`render.sh` read after the committed file.

### D4. Deploy owns one marked block in the boot config

Deploy writes the overlay inside a block it can find again:

```
# vyajena-status begin (managed by deploy.sh)
dtoverlay=piscreen,drm,speed=16000000,rotate=90
# vyajena-status end
```

It adds, replaces or removes only that block, keeps a backup of the previous
file, and prints "reboot needed" when the settings in effect changed (comments
and a repeated section header do not count). The block starts with `[all]` so
it applies whatever section the file ended in.

Spec corrected while building: it said "when the block changed". On a host
whose overlay was added by hand, the first deploy only moves that line into the
block, which changes the block but nothing the firmware reads; asking for a
reboot of a live server there would be wrong. It never reboots. A
copy of the same overlay line outside the block, added by hand earlier, is
taken into the block, so the overlay is not applied twice.

### D5. What the screen shows

Service names and `up`/`DOWN`, uptime, temperature, memory percent, disk
percent, and the time of the last refresh. No address, port, hostname or
username: the screen sits in a room, and the repository's rule that deployment
details stay private applies to it too. A wall-clock time is shown so a frozen
screen is recognisable.

### D6. Check

`check.sh` gains a `status-display` group. Setting on: the unit is active, its
sandbox properties match, `getty@tty1` is not running, the boot block is
present. Setting empty: the unit and the block are absent.

## Risks / Trade-offs

- [No login prompt on the LCD console] → SSH is the admin path already; the
  other virtual consoles still offer a password login to someone with a
  keyboard, as today (see Open Questions).
- [`cgroup.events` says a unit has processes, not that systemd calls it
  active] → for these always-restarting services the two agree except in the
  seconds between a crash and its restart, where the screen shows DOWN.
- [Backlight on all day] → an LCD does not burn in; power cost is small.
  Blanking is left as an open question.
- [CI has no panel] → file-level tests run in CI; the picture itself is
  verified on a host with the panel at deploy, with the owner's sign-off.
- [A wrong overlay line can leave the LCD white] → the server still boots and
  SSH still works; deploy keeps a backup of the boot config.

## Migration Plan

1. Merge with `STATUS_DISPLAY=` empty in the committed `server.conf`.
2. An owner with the panel sets `STATUS_DISPLAY=piscreen` in their own
   `server.conf` and, after their sign-off, runs `deploy/server/deploy.sh`: it
   installs the unit and writes the managed block. A reboot is needed only if
   the overlay was not already in the boot config.
3. `deploy/server/check.sh` must pass.

Rollback: set `STATUS_DISPLAY=` and deploy; the login prompt returns to `tty1`.

## Open Questions

- Should the other virtual consoles (`tty2`–`tty6`) stop offering a login, so
  the host has no local login at all? Default in this change: left as they are.
- Should the screen blank at night or after a period, to save the backlight?
  Default: always on.
