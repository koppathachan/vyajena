#!/usr/bin/env bash
# shellcheck disable=SC2153 # the ports are set by network.sh
# Installs or upgrades the vyajena2 server on the server over SSH (server-deployment
# design D5). Run on the Mac from anywhere in the repo:
#
#   deploy/server/deploy.sh               build, harden, install, restart
#   deploy/server/deploy.sh --no-build    install target/server/{vyajena-server,vyajena-notify,rathole} as is
#   deploy/server/deploy.sh --rollback    swap back the previous server and notifier binaries
#   deploy/server/deploy.sh --reset       pre-change step, then DELETE the group: a fresh
#                                     Server with a new pin (asks for the server id)
#   deploy/server/deploy.sh --reset-review  wipe only the store reviewers' server
#                                     (no pre-change step; asks for its server id)
#   deploy/server/deploy.sh --review-invite save the review server's reusable admin
#                                     invite to an owner-only file (installs nothing)
#   deploy/server/deploy.sh --rotate-tls [--strand <user@server>[,...]]
#                                     pre-change step, check every active device is ready,
#                                     then replace the TLS key; devices follow it
#                                     (installs nothing else)
#
# To recover a LOCKED-OUT ADMIN (device key store lost), do NOT use --reset:
# that wipes the whole server. Instead, on the server as the service user, run
# the surgical break-glass reset (change admin-recovery):
#   server admin-reset --config /etc/vyajena/config.toml [--passphrase <p>]
# It needs host access to /var/lib/vyajena (that IS the authority; there is no
# network reset path), marks only the admin removed and revokes the admin's
# devices and unused invites, and leaves every other user, group, DM, the TLS
# pin and stored messages intact. Restart the server (systemctl restart
# vyajena) to re-mint the admin's bootstrap invite (saved to the owner-only
# file in INVITE_DIR, as on first start), then re-register the admin from it.
# The admin re-keys, so every member will be asked to re-trust the admin's new
# safety number in the app — warn them out of band.
#
# SERVER=user@host overrides the target (default: SERVER in
# ~/.vyajena-relay/network.conf, deploy/network.sh). The login
# needs passwordless sudo. The server config, the tunnel and its token come
# from ~/.vyajena-relay/ through deploy/relay/render.sh (relay design D5, D6).
# The push keys (fcm-service-account.json, AuthKey_<key id>.p8) come from the
# owner-only ~/.vyajena-push/ (PUSH_DIR overrides) and go only to the notifier,
# /var/lib/vyajena-notify/push (push-notifier; notifier-service design D8):
# deploy starts vyajena-notify and waits for its sockets before it restarts the
# chat server, which holds no push key, then deletes the chat server's old
# /var/lib/vyajena/push. Without keys the notifier answers NO_CREDENTIALS.
# --rollback to a server from before the notifier puts the keys back in
# /var/lib/vyajena/push and runs it with --push, and stops the notifier.
# Except with --reset, the database and keys in /var/lib/vyajena are never
# touched, so the TLS pin and the users survive every upgrade. A new bootstrap
# invite is saved to an owner-only file in INVITE_DIR (default
# ~/.vyajena-relay/invites), never printed.
#
# --reset and --rotate-tls first run the owner's own pre-change step, PRE_CHANGE
# (default ~/.vyajena-relay/pre-change.sh, kept outside the repository), with
# SERVER set. If it is missing, not executable or fails, nothing changes.
#
# Images (change media-blobs): BLOB_DIR in deploy/server/server.conf, empty by default,
# names the path the owner's drive is mounted at. Set, deploy renders the
# server's [blob_store] from it, lets the service write that path through a
# systemd drop-in and, only if the path is on a mount of its own, gives it to
# the service user (0700). Deploy never mounts anything and never writes blobs
# to internal storage; with the drive absent it warns and the server serves text.
#
# Status screen (change host-status-display): STATUS_DISPLAY in server.conf,
# empty for none. Set, deploy installs vyajena-status and its unit on the first
# console and keeps the display's overlay in one marked block of
# /boot/firmware/config.txt. It never reboots: it says when a reboot is needed.
#
# TLS key rotation (change tls-key-rotation): once the owner's copy of the rotation
# authority (~/.vyajena-relay/tls-rotation.key, deploy/relay/secrets.sh) is
# verified, deploy installs its public half in /var/lib/vyajena/keys, once; the
# server's certificate then carries it and devices learn it. Until then deploy
# says the copy must be verified first and installs no authority.
# --rotate-tls runs the pre-change step (and stops if it fails), runs `rotate-tls status`
# on the server (and stops while an active device is not ready, unless every
# such device belongs to a user named with --strand), has the server prepare
# the next key, signs the statement on the Mac, commits it on the server,
# restarts vyajena.service and checks that the relay presents the new key.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# The real addresses and ports (change generic-deployment).
# shellcheck source=../network.sh
. "$HERE/../network.sh"
readonly SERVER
# The rotation authority on the Mac (change tls-key-rotation).
# shellcheck source=rotation.sh
. "$HERE/rotation.sh"
REPO="$(cd "$HERE/../.." && pwd)"
BINARY="$REPO/target/server/vyajena-server"
NOTIFY_BINARY="$REPO/target/server/vyajena-notify"
REFEREED_BINARY="$REPO/target/server/refereed"
RATHOLE="$REPO/target/server/rathole"
RENDER="$REPO/deploy/relay/render.sh"
INVITE_DIR="${INVITE_DIR:-${RELAY_SECRETS:-$HOME/.vyajena-relay}/invites}"
PRE_CHANGE="${PRE_CHANGE:-${RELAY_SECRETS:-$HOME/.vyajena-relay}/pre-change.sh}"
PUSH_DIR="${PUSH_DIR:-$HOME/.vyajena-push}"
readonly HERE REPO BINARY NOTIFY_BINARY REFEREED_BINARY RATHOLE RENDER INVITE_DIR PRE_CHANGE PUSH_DIR
# The game referee daemon (game-referee design D1) is installed additively only
# when REFEREE=yes in network.conf; unset, the real/review/instance path is
# untouched. Normalised here so every check below is a plain "= yes".
REFEREE="${REFEREE:-}"
# BLOB_DIR: where image blobs live (empty: images off). STATUS_DISPLAY: the
# status screen (empty: none). SERVER_CONF overrides.
# shellcheck source=server.conf
. "${SERVER_CONF:-$HERE/server.conf}"
# An owner's own values (same keys) live outside the repository and win.
if [ -f "${RELAY_SECRETS:-$HOME/.vyajena-relay}/server.conf" ]; then
  # shellcheck source=server.conf
  . "${RELAY_SECRETS:-$HOME/.vyajena-relay}/server.conf"
fi

die() {
  echo "deploy.sh: $*" >&2
  exit 1
}

say() {
  echo "==> $*" >&2
}

# One SSH session stays open for the whole deploy; staged changes go through
# it, and access is proved with new connections (prove_access).
CONTROL="$(mktemp -u "${TMPDIR:-/tmp}/vyajena-deploy.XXXXXX")"
readonly CONTROL

server() {
  ssh -o ControlPath="$CONTROL" "$SERVER" "$@"
}

open_session() {
  ssh -o BatchMode=yes -o ConnectTimeout=10 -o ControlMaster=yes \
    -o ControlPath="$CONTROL" -o ServerAliveInterval=5 -fN "$SERVER" ||
    die "cannot reach $SERVER over SSH"
  trap close_session EXIT
}

# The staging folder on the server while a deploy runs. It holds the push keys,
# the tunnel token and the configs, so an early exit removes it too.
REMOTE_STAGING=""

close_session() {
  if [ -n "$REMOTE_STAGING" ]; then
    ssh -o ControlPath="$CONTROL" "$SERVER" rm -rf -- "$REMOTE_STAGING" 2>/dev/null || true
    REMOTE_STAGING=""
  fi
  ssh -o ControlPath="$CONTROL" -O exit "$SERVER" 2>/dev/null || true
}

# A brand-new SSH connection, not the open session: proves the server still lets
# the owner in after a staged change.
prove_access() {
  local _
  for _ in $(seq 1 15); do
    if ssh -o BatchMode=yes -o ConnectTimeout=5 -o ControlMaster=no \
      -o ControlPath=none "$SERVER" true 2>/dev/null; then
      return 0
    fi
    sleep 2
  done
  return 1
}

# Applies one lock-out-prone step with harden.sh's automatic undo armed.
staged_step() {
  local staging="$1" step="$2"
  if ! server sudo bash "$staging/harden.sh" needs "$step"; then
    say "$step: already in place"
    return 0
  fi
  say "$step: applying (undone automatically in 2 minutes unless proved)"
  server sudo bash "$staging/harden.sh" stage "$step"
  sleep 3
  if ! prove_access; then
    die "$step: a new SSH connection to $SERVER failed; the undo restores it within 2 minutes. Do not retry before then."
  fi
  server sudo bash "$staging/harden.sh" commit "$step"
}

# --- run on the server as root (sent with declare -f) ----------------------------

# remote_wait_ready <unit> <port>: the unit is active and listens on loopback <port>.
remote_wait_ready() {
  local unit="$1" port="$2" _
  for _ in $(seq 1 40); do
    if systemctl is-active --quiet "$unit" &&
      ss -tlnH "sport = :$port" | grep -q .; then
      return 0
    fi
    sleep 0.5
  done
  journalctl -u "$unit" -n 30 --no-pager >&2
  echo "$unit is not active and listening on $port" >&2
  return 1
}

# remote_report <since> <first> [unit label]: the pin, and on a first start the
# bootstrap invite line; lines get "<label>: " so deploy.sh can tell the
# servers apart (the review server's are "review: ...").
remote_report() {
  local since="$1" first="$2" unit="${3:-vyajena.service}" label="${4:-}" log
  log="$(journalctl -u "$unit" -o cat --no-pager --since "@$since")"
  {
    grep -m1 "TLS key pin" <<<"$log" | grep -o 'tls_spki_sha256=[0-9a-f]*' || true
    if [ "$first" = yes ]; then
      echo "First install. The bootstrap invite (once; copy the payload to the admin's first device):"
      grep "bootstrap admin invite created" <<<"$log" || echo "(none logged: see journalctl -u $unit)"
    else
      grep "bootstrap invite printed at first start is still valid" <<<"$log" || true
    fi
  } | sed "s/^/${label:+$label: }/"
}

remote_wait_tunnel() {
  local _
  for _ in $(seq 1 20); do
    systemctl is-active --quiet vyajena-tunnel.service && return 0
    sleep 0.5
  done
  journalctl -u vyajena-tunnel.service -n 30 --no-pager >&2
  echo "vyajena-tunnel.service is not active" >&2
  return 1
}

# Deletes the group (server-deployment: Scripted reset; relay design D9): only
# ever called by remote_install with reset=yes, after the pre-change step passed.
# The group's image blobs go too: with the database gone nothing would ever
# delete them. Only files named as blobs are removed (32 hex digits, or a
# leftover temporary one), and only in the blob store's own folder.
remote_wipe() {
  set -euo pipefail
  local blob_dir="${1:-}"
  systemctl stop vyajena-tunnel.service vyajena.service 2>/dev/null || true
  if [ -d /var/lib/vyajena ]; then
    find /var/lib/vyajena -mindepth 1 -delete
  fi
  echo "deleted the database and keys in /var/lib/vyajena" >&2
  if [ -n "$blob_dir" ] && [ -d "$blob_dir" ]; then
    # A shell glob, not find -regex: GNU find (the server) reads \{32\} differently
    # from BSD find, and a reset must really remove the blobs.
    local pat f base
    pat="$(printf '[0-9a-f]%.0s' $(seq 1 32))"
    for f in "$blob_dir"/* "$blob_dir"/.tmp-* "$blob_dir"/.probe-*; do
      # Only plain files (an unmatched glob stays literal and is skipped).
      if [ -f "$f" ] && [ ! -L "$f" ]; then
        base="${f##*/}"
        # shellcheck disable=SC2254 # the unquoted pattern is the point
        case "$base" in
          $pat | .tmp-* | .probe-*) rm -f -- "$f" ;;
        esac
      fi
    done
    echo "deleted the image blobs in $blob_dir" >&2
  fi
}

# The blob store's part of an install (server-deployment: Blob store deployment):
# lets the service write the blob path and gives the path to the service user,
# when that is safe. An unset path removes the drop-in: images are off.
#
# Deploy never mounts a drive and never makes the folder. It chowns and chmods
# the path only when the path is on a mount of its own: if the drive is not
# mounted the path is missing or on internal storage, and handing that to the
# service would let blobs land there. The drop-in's leading "-" lets the
# service start when the path is absent; it picks the path up at its next
# start once the drive is mounted.
remote_blob_store() {
  set -euo pipefail
  # VYAJENA_DROPIN_DIR is only for the tests that run this function; the
  # function is sent over SSH, where it is never set.
  local dir="${1:-}" dropin_dir="${VYAJENA_DROPIN_DIR:-/etc/systemd/system/vyajena.service.d}" target
  local dropin="$dropin_dir/blob-store.conf"
  if [ -z "$dir" ]; then
    rm -f "$dropin"
    rmdir "$dropin_dir" 2>/dev/null || true
    echo "blob store: BLOB_DIR is not set; images are off" >&2
    return 0
  fi
  install -d -m 0755 -o root -g root "$dropin_dir"
  printf '[Service]\n# media-blobs: the blob store'"'"'s folder is the one path besides the\n# state directory the server may write. "-": absent while the drive is.\nReadWritePaths=-%s\n' "$dir" >"$dropin"
  chmod 0644 "$dropin"
  if [ ! -d "$dir" ]; then
    echo "WARN blob store: $dir does not exist (drive not mounted?); images stay unavailable until it is mounted and vyajena.service is restarted" >&2
    return 0
  fi
  target="$(findmnt -n -o TARGET -T "$dir")"
  if [ "$target" = / ]; then
    echo "WARN blob store: $dir is on the main storage, not on a mount of its own; left alone, images stay unavailable" >&2
    return 0
  fi
  if chown vyajena:vyajena "$dir" && chmod 0700 "$dir"; then
    echo "blob store: $dir (on $target) is the service's, mode 0700" >&2
  else
    echo "WARN blob store: cannot give $dir to the service user (is the drive ext4?); images stay unavailable" >&2
  fi
}

# Keeps the display's overlay in one marked block of the boot config
# (server-deployment: Status display install and check). remote_boot_block
# <config.txt> <overlay line, or empty for none>: adds, replaces or removes
# only that block; every other line stays. A copy of the same overlay line
# outside the block (added by hand before this change) is taken into the
# block, so it is not applied twice. Never reboots: when the settings in
# effect changed it says a reboot is needed.
remote_boot_block() {
  set -euo pipefail
  local file="$1" overlay="${2:-}" new kept
  local begin="# vyajena-status begin (managed by deploy.sh)" end="# vyajena-status end"
  local hand_note="# 3.5 inch SPI LCD (ILI9486) + XPT2046 touch"
  if [ ! -f "$file" ]; then
    echo "WARN status display: no $file; the display overlay is not managed" >&2
    return 0
  fi
  # Everything but the block (and, when it is set, the hand-added copy);
  # trailing blank lines go, so a second run changes nothing.
  kept="$(awk -v b="$begin" -v e="$end" -v o="$overlay" -v n="$hand_note" '
    $0 == b {skip = 1; next}
    $0 == e {skip = 0; next}
    skip {next}
    o != "" && ($0 == o || $0 == n) {next}
    {print}' "$file")"
  new="$(mktemp)"
  printf '%s\n' "$kept" >"$new"
  if [ -n "$overlay" ]; then
    printf '\n%s\n[all]\n%s\n%s\n' "$begin" "$overlay" "$end" >>"$new"
  fi
  if cmp -s "$file" "$new"; then
    rm -f "$new"
    return 0
  fi
  # The settings in effect: no comments, no blank lines, a repeated section
  # header once.
  effective() { grep -v -e '^[[:space:]]*#' -e '^[[:space:]]*$' "$1" | uniq; }
  local changed=no
  if [ "$(effective "$file")" != "$(effective "$new")" ]; then changed=yes; fi
  cp -p "$file" "$file.vyajena-bak"
  cat "$new" >"$file"
  rm -f "$new"
  echo "status display: updated $file (previous copy: $file.vyajena-bak)" >&2
  if [ "$changed" = yes ]; then
    echo "REBOOT NEEDED status display: the display settings in $file changed; reboot the server for them to take effect" >&2
  fi
}

# The status screen's part of an install (server-deployment: Optional status
# display). remote_status_display <staging> <STATUS_DISPLAY> <BLOB_DIR>.
# Set: installs the script and the unit on the first console, where the login
# prompt is masked so the two never fight for it, and writes the boot block.
# Empty: removes all of that and gives the console back to the login prompt;
# on a host that never had it, nothing changes.
remote_status_display() {
  set -euo pipefail
  # VYAJENA_STATUS_ROOT is only for the tests that run this function.
  local staging="$1" setting="${2:-}" blob_dir="${3:-}" root="${VYAJENA_STATUS_ROOT:-}"
  local unit="$root/etc/systemd/system/vyajena-status.service"
  local bin="$root/usr/local/bin/vyajena-status"
  local boot="$root/boot/firmware/config.txt" overlay drive="" had=no _
  case "$setting" in
    "")
      if [ -e "$unit" ] || [ -e "$bin" ]; then had=yes; fi
      if [ "$had" = yes ]; then
        systemctl disable --now --quiet vyajena-status.service 2>/dev/null || true
        rm -f "$unit" "$bin"
        systemctl daemon-reload
        systemctl unmask --quiet getty@tty1.service
        systemctl start getty@tty1.service
      fi
      remote_boot_block "$boot" ""
      echo "status display: STATUS_DISPLAY is not set; off" >&2
      return 0
      ;;
    piscreen) overlay="dtoverlay=piscreen,drm,speed=16000000,rotate=90" ;;
    *)
      echo "status display: unknown STATUS_DISPLAY '$setting'" >&2
      return 1
      ;;
  esac
  # The drive line shows the blob store's mount, when it is on one of its own.
  if [ -n "$blob_dir" ] && [ -d "$blob_dir" ]; then
    drive="$(findmnt -n -o TARGET -T "$blob_dir" 2>/dev/null || true)"
    if [ "$drive" = / ]; then drive=""; fi
  fi
  cp "$staging/vyajena-status" "$bin.new"
  chmod 0755 "$bin.new"
  mv -f "$bin.new" "$bin"
  sed "s|@STATUS_DRIVE@|$drive|" "$staging/vyajena-status.service" >"$unit"
  chmod 0644 "$unit"
  remote_boot_block "$boot" "$overlay"
  systemctl daemon-reload
  systemctl mask --quiet getty@tty1.service
  systemctl stop getty@tty1.service
  systemctl enable --quiet vyajena-status.service
  systemctl restart vyajena-status.service
  for _ in $(seq 1 20); do
    if systemctl is-active --quiet vyajena-status.service; then
      echo "status display: vyajena-status.service is on the first console" >&2
      return 0
    fi
    sleep 0.5
  done
  journalctl -u vyajena-status.service -n 30 --no-pager >&2
  echo "vyajena-status.service is not active" >&2
  return 1
}

# Wipes only the store reviewers' server (review-server: Review reset): never
# /var/lib/vyajena. Called by remote_install with reset_review=yes.
remote_wipe_review() {
  set -euo pipefail
  systemctl stop vyajena-review.service 2>/dev/null || true
  if [ -d /var/lib/vyajena-review ]; then
    find /var/lib/vyajena-review -mindepth 1 -delete
  fi
  echo "deleted the review server's database and keys in /var/lib/vyajena-review" >&2
}

# remote_push_keys <staged> [user]: puts the staged push keys into
# /var/lib/<user>/push (0700, files 0600, owned by <user>, default
# vyajena-notify, the notifier) and removes any the Mac no longer has
# (server-deployment: Deploy moves the push credentials to the notifier). Only a
# rollback to a server from before the notifier passes vyajena. The review
# server never gets them.
remote_push_keys() {
  set -euo pipefail
  local staged="$1" owner="${2:-vyajena-notify}" f name
  local dir="/var/lib/$owner/push"
  install -d -m 0700 -o "$owner" -g "$owner" "/var/lib/$owner"
  install -d -m 0700 -o "$owner" -g "$owner" "$dir"
  for f in "$dir"/*; do
    [ -e "$f" ] || continue
    name="${f##*/}"
    if [ ! -e "$staged/$name" ]; then
      rm -f -- "$f"
      echo "removed push key $name (not in the Mac's folder)" >&2
    fi
  done
  for f in "$staged"/*; do
    [ -e "$f" ] || continue
    install -m 0600 -o "$owner" -g "$owner" "$f" "$dir/${f##*/}"
  done
}

# remote_wait_notify: the notifier is active and both its sockets exist.
remote_wait_notify() {
  local _
  for _ in $(seq 1 40); do
    if systemctl is-active --quiet vyajena-notify.service &&
      [ -S /run/vyajena-notify/chat.sock ] && [ -S /run/vyajena-notify/game.sock ]; then
      return 0
    fi
    sleep 0.5
  done
  journalctl -u vyajena-notify -n 30 --no-pager >&2
  echo "vyajena-notify is not active with both sockets" >&2
  return 1
}

# remote_install_binary <staged> <installed>: installs a new build, keeping the
# previous one as <installed>.prev for --rollback (the same build again keeps
# the real previous one).
remote_install_binary() {
  local staged="$1" bin="$2"
  install -m 0755 -o root -g root "$staged" "$bin.new"
  if [ ! -e "$bin" ]; then
    mv "$bin.new" "$bin"
  elif cmp -s "$bin" "$bin.new"; then
    rm -f "$bin.new"
  else
    mv -f "$bin" "$bin.prev"
    mv "$bin.new" "$bin"
  fi
}

# remote_notifier_install <staging>: the notifier's config, units, binary and
# keys (push-notifier; notifier-service design D8). The units are installed, not
# started: remote_install starts the notifier before the chat server.
remote_notifier_install() {
  set -euo pipefail
  local staging="$1"
  install -d -m 0755 -o root -g root /etc/vyajena-notify
  install -m 0644 -o root -g root "$staging/push.toml" /etc/vyajena-notify/push.toml
  local unit
  for unit in vyajena-notify.service vyajena-notify-chat.socket vyajena-notify-game.socket; do
    install -m 0644 -o root -g root "$staging/$unit" "/etc/systemd/system/$unit"
  done
  remote_install_binary "$staging/vyajena-notify" /usr/local/bin/vyajena-notify
  remote_push_keys "$staging/push"
}

# remote_notifier_start: (re)starts the notifier with its sockets and waits for
# them, so the chat server's first wake finds it.
remote_notifier_start() {
  set -euo pipefail
  systemctl enable --quiet vyajena-notify-chat.socket vyajena-notify-game.socket vyajena-notify.service
  systemctl restart vyajena-notify-chat.socket vyajena-notify-game.socket
  systemctl restart vyajena-notify.service
  remote_wait_notify
}

# Databases from before the server was named generically (change
# generic-deployment) are moved to their new name, with their WAL, once, with the
# services stopped; nothing is copied or deleted. The next restart opens them.
remote_rename_legacy_database() {
  set -euo pipefail
  local legacy="pi.sqlite" current="server.sqlite" dir suffix stopped=no
  for dir in /var/lib/vyajena /var/lib/vyajena-review; do
    if [ -e "$dir/$legacy" ] && [ ! -e "$dir/$current" ]; then
      if [ "$stopped" = no ]; then
        systemctl stop vyajena-tunnel.service vyajena.service vyajena-review.service 2>/dev/null || true
        stopped=yes
      fi
      for suffix in "" -wal -shm; do
        if [ -e "$dir/$legacy$suffix" ]; then mv "$dir/$legacy$suffix" "$dir/$current$suffix"; fi
      done
      echo "renamed $dir/$legacy to $current" >&2
    fi
  done
}

# The game referee daemon's part of an install (game-referee design D1):
# additive and gated on `want` = yes, so with REFEREE unset nothing here runs and
# the real/review/instance path is untouched. Installs the refereed user, its
# config /etc/refereed/refereed.toml, the refereed.service unit and the
# /usr/local/bin/refereed binary, then enables and (re)starts it. StateDirectory
# makes /var/lib/refereed 0700; the daemon writes referee.keys 0600 itself. On
# first start the daemon needs the invite in refereed.toml (owner-pasted); if it
# is absent it exits and systemd retries, which is reported, not fatal to deploy.
remote_refereed() {
  set -euo pipefail
  local staging="$1" want="$2"
  [ "$want" = yes ] || return 0
  if [ ! -e "$staging/refereed" ] || [ ! -e "$staging/refereed.toml" ]; then
    echo "WARN refereed: REFEREE=yes but no refereed binary/config staged; run deploy/server/build.sh" >&2
    return 0
  fi
  if ! getent passwd refereed >/dev/null; then
    useradd --system --user-group --no-create-home --shell /usr/sbin/nologin refereed
  fi
  # The notifier's game socket is its alone (harden.sh notifier_users does the
  # same on later deploys).
  if getent group vyajena-notify-game >/dev/null &&
    ! id -nG refereed | tr ' ' '\n' | grep -qx vyajena-notify-game; then
    usermod -aG vyajena-notify-game refereed
  fi
  install -d -m 0755 -o root -g root /etc/refereed
  # 0640 root:refereed: the owner-pasted first-run invite is for refereed alone.
  install -m 0640 -o root -g refereed "$staging/refereed.toml" /etc/refereed/refereed.toml
  install -m 0644 -o root -g root "$staging/refereed.service" /etc/systemd/system/refereed.service
  install -m 0755 -o root -g root "$staging/refereed" /usr/local/bin/refereed
  systemctl daemon-reload
  systemctl enable --quiet refereed.service
  systemctl restart refereed.service
  sleep 2
  if systemctl is-active --quiet refereed.service; then
    echo "refereed: active" >&2
  else
    echo "WARN refereed: not active (first start needs the invite in /etc/refereed/refereed.toml); journalctl -u refereed" >&2
  fi
}

# Installs the rotation authority's public half in the real server's key folder
# (change tls-key-rotation, design D2), once: it is the root the server verifies
# its statement chain from, so a different one already there is left alone (an
# authority change travels in a signed statement, never by replacing the file).
remote_rotation_authority() {
  set -euo pipefail
  # VYAJENA_KEY_DIR is only for the tests that run this function.
  local public="${1:-}" dir="${VYAJENA_KEY_DIR:-/var/lib/vyajena/keys}"
  local file="$dir/tls_rotation_authority.pub"
  [ -n "$public" ] || return 0
  [[ "$public" =~ ^[0-9a-f]{64}$ ]] || { echo "rotation authority: not 64 hex digits" >&2; return 1; }
  if [ -e "$file" ]; then
    if [ "$(tr -d '[:space:]' <"$file")" != "$public" ]; then
      echo "WARN rotation authority: $file holds another authority; left alone" >&2
    fi
    return 0
  fi
  if [ -z "${VYAJENA_KEY_DIR:-}" ]; then
    install -d -m 0700 -o vyajena -g vyajena /var/lib/vyajena "$dir"
  fi
  printf '%s\n' "$public" >"$file.new"
  chmod 0600 "$file.new"
  if [ -z "${VYAJENA_KEY_DIR:-}" ]; then chown vyajena:vyajena "$file.new"; fi
  mv -f "$file.new" "$file"
  echo "rotation authority: installed in $file" >&2
}

remote_install() {
  set -euo pipefail
  local staging="$1" reset="$2" reset_review="$3" blob_dir="${4:-}"
  local server_port="$5" review_port="$6" egress_port="$7" instances="${8:-}"
  local authority="${9:-}"
  local bin=/usr/local/bin/vyajena-server first=no review_first=no since
  [ -e "$bin" ] || first=yes
  [ -e /var/lib/vyajena-review/keys ] || review_first=yes
  if [ "$reset" = yes ]; then
    remote_wipe "$blob_dir"
    first=yes
  fi
  if [ "$reset_review" = yes ]; then
    remote_wipe_review
    review_first=yes
  fi
  remote_rename_legacy_database
  install -m 0644 -o root -g root "$staging/config.toml" /etc/vyajena/config.toml
  install -m 0644 -o root -g root "$staging/vyajena-egress.service" /etc/systemd/system/vyajena-egress.service
  remote_notifier_install "$staging"
  install -m 0644 -o root -g root "$staging/review.toml" /etc/vyajena/review.toml
  install -m 0644 -o root -g root "$staging/vyajena-review.service" /etc/systemd/system/vyajena-review.service
  install -m 0600 -o root -g root "$staging/tunnel.toml" /etc/vyajena/tunnel.toml
  install -m 0644 -o root -g root "$staging/vyajena-tunnel.service" /etc/systemd/system/vyajena-tunnel.service
  install -m 0755 -o root -g root "$staging/rathole" /usr/local/bin/rathole
  install -m 0644 -o root -g root "$staging/vyajena.service" /etc/systemd/system/vyajena.service
  remote_blob_store "$blob_dir"
  # The instance template (multi-server-instances design D3): additive, so the
  # legacy real and review units above are untouched. Per-instance configs and
  # users are written by provision.sh, not here; upgrades reuse them.
  install -m 0644 -o root -g root "$staging/vyajena@.service" /etc/systemd/system/vyajena@.service
  if [ "$first" = yes ]; then
    install -m 0755 -o root -g root "$staging/vyajena-server" "$bin"
  else
    remote_install_binary "$staging/vyajena-server" "$bin"
  fi
  systemctl daemon-reload
  systemctl enable --quiet vyajena-egress.service vyajena.service vyajena-review.service
  systemctl restart vyajena-egress.service
  remote_wait_ready vyajena-egress.service "$egress_port"
  # The notifier first, with both sockets, then the chat server without --push
  # (server-deployment: Deploy moves the push credentials to the notifier).
  remote_notifier_start
  remote_rotation_authority "$authority"
  since="$(date +%s)"
  systemctl restart vyajena.service
  remote_wait_ready vyajena.service "$server_port"
  # Healthy without keys of its own: the chat server's old ones go.
  if [ -e /var/lib/vyajena/push ] || [ -e /etc/vyajena/push.toml ]; then
    rm -rf /var/lib/vyajena/push /etc/vyajena/push.toml
    echo "removed the chat server's old push credentials (/var/lib/vyajena/push): the notifier holds them" >&2
  fi
  systemctl restart vyajena-review.service
  remote_wait_ready vyajena-review.service "$review_port"
  systemctl enable --quiet vyajena-tunnel.service
  systemctl restart vyajena-tunnel.service
  remote_wait_tunnel
  remote_report "$since" "$first"
  remote_report "$since" "$review_first" vyajena-review.service review
  # Each extra instance (multi-server-instances design D4): share the one binary,
  # so an upgrade restarts them too. Their configs and users were made by
  # provision.sh; a missing config means the instance was never provisioned.
  local row name port
  for row in $instances; do
    name="${row%%:*}"
    port="${row##*:}"
    if [ -e "/etc/vyajena/$name/config.toml" ]; then
      systemctl enable --quiet "vyajena@$name.service"
      systemctl restart "vyajena@$name.service"
      remote_wait_ready "vyajena@$name.service" "$port"
    else
      echo "WARN instance $name: no /etc/vyajena/$name/config.toml; run deploy/server/provision.sh $name <server_id>" >&2
    fi
  done
}

remote_rollback() {
  set -euo pipefail
  local staging="$1" server_port="$2" review_port="$3"
  local bin=/usr/local/bin/vyajena-server notify=/usr/local/bin/vyajena-notify since help
  local unit=/etc/systemd/system/vyajena.service config=/etc/vyajena/config.toml
  [ -e "$bin.prev" ] || { echo "no previous binary ($bin.prev)" >&2; return 1; }
  mv -f "$bin" "$bin.rollback"
  mv -f "$bin.prev" "$bin"
  mv -f "$bin.rollback" "$bin.prev"
  if [ -e "$notify.prev" ]; then
    mv -f "$notify" "$notify.rollback"
    mv -f "$notify.prev" "$notify"
    mv -f "$notify.rollback" "$notify.prev"
  fi
  help="$("$bin" --help 2>&1 || true)"
  if grep -q -- '--push' <<<"$help"; then
    # A server from before the notifier (notifier-service design D8): it reads
    # its own keys with --push and knows no [notifier]. Its keys go back in
    # /var/lib/vyajena/push, as a deploy installs them, and the notifier stops.
    remote_push_keys "$staging/push" vyajena
    sed 's|^credentials_dir = .*|credentials_dir = "/var/lib/vyajena/push"|; /^chat_socket = /d; /^game_socket = /d' \
      "$staging/push.toml" >/etc/vyajena/push.toml
    chmod 0644 /etc/vyajena/push.toml
    sed -i '/^# Wake pings go through the notifier/,/^socket = /d' "$config"
    grep -q -- ' --push ' "$unit" ||
      sed -i 's|^ExecStart=/usr/local/bin/vyajena-server --config /etc/vyajena/config.toml$|& --push /etc/vyajena/push.toml|' "$unit"
    systemctl disable --now --quiet vyajena-notify.service vyajena-notify-chat.socket vyajena-notify-game.socket 2>/dev/null || true
    systemctl daemon-reload
    systemctl restart vyajena-egress.service
    echo "the previous server predates the notifier: it runs with --push and its own keys; vyajena-notify is off" >&2
  elif grep -q 'notifier' <<<"$help"; then
    # A server with the notifier (rolling forward again): no --push, the
    # [notifier] socket, and the notifier running with the keys.
    sed -i 's| --push /etc/vyajena/push.toml||' "$unit"
    grep -q '^\[notifier\]' "$config" ||
      printf '\n# Wake pings go through the notifier.\n[notifier]\nsocket = "/run/vyajena-notify/chat.sock"\n' >>"$config"
    remote_push_keys "$staging/push"
    systemctl daemon-reload
    systemctl restart vyajena-egress.service
    remote_notifier_start
    rm -rf /var/lib/vyajena/push /etc/vyajena/push.toml
  else
    # A binary from before push has no --push and no egress-proxy (push design,
    # Rollback): run it without them. The next normal deploy puts them back.
    sed -i 's| --push /etc/vyajena/push.toml||' "$unit"
    sed -i '/^# Wake pings go through the notifier/,/^socket = /d' "$config"
    systemctl disable --now --quiet vyajena-egress.service vyajena-notify.service \
      vyajena-notify-chat.socket vyajena-notify-game.socket 2>/dev/null || true
    systemctl daemon-reload
    echo "the previous binary predates push: vyajena.service runs without --push, vyajena-egress is off" >&2
  fi
  since="$(date +%s)"
  systemctl restart vyajena.service vyajena-review.service
  remote_wait_ready vyajena.service "$server_port"
  remote_wait_ready vyajena-review.service "$review_port"
  remote_report "$since" no
}

# -----------------------------------------------------------------------------

run_remote() {
  local fn="$1"
  shift
  { declare -f remote_wait_ready remote_wait_tunnel remote_wipe remote_wipe_review remote_report \
      remote_wait_notify remote_install_binary remote_notifier_install remote_notifier_start \
      remote_push_keys remote_blob_store remote_rename_legacy_database \
      remote_boot_block remote_status_display remote_rotation_authority "$fn"
    printf '%s' "$fn"; printf ' %q' "$@"; echo; } |
    server sudo bash -s
}

# Prints the deploy report, but saves a bootstrap invite line to an
# owner-only file outside the repo instead of showing it (design D9).
divert_invite() {
  local line file
  while IFS= read -r line; do
    if [[ "$line" == *"bootstrap admin invite created"* ]]; then
      local kind=bootstrap-invite who="real server"
      if [[ "$line" == "review: "* ]]; then
        kind=review-bootstrap-invite
        who="review server"
      fi
      file="$INVITE_DIR/$kind-$(date -u +%Y%m%dT%H%M%SZ).txt"
      (umask 077; mkdir -p "$INVITE_DIR"; : >>"$file")
      printf '%s\n' "$line" >>"$file"
      echo "$who: bootstrap invite saved to $file (owner only; paste its payload on that server's admin device)"
    else
      printf '%s\n' "$line"
    fi
  done
}

# The store reviewers' server's reusable admin invite (change
# review-admin-invite), read on the server by the host-only `review-invite`
# subcommand as the review service user, and saved to an owner-only file. The
# payload is never printed. The same invite comes back every time until
# --reset-review.
save_review_invite() {
  local payload file
  payload="$(server sudo -u vyajena-review /usr/local/bin/vyajena-server review-invite \
    --config /etc/vyajena/review.toml | grep -E '^[A-Za-z0-9_-]{100,}$' | tail -n1)" ||
    die "could not read the review invite (is [review] reusable_admin_invite = true deployed?)"
  [ -n "$payload" ] || die "the review server printed no invite"
  file="$INVITE_DIR/review-admin-invite-$(date -u +%Y%m%dT%H%M%SZ).txt"
  (umask 077; mkdir -p "$INVITE_DIR"; printf '%s\n' "$payload" >"$file")
  say "review server: reusable admin invite saved to $file (owner only; paste it into the store forms)"
}

# mode_of <path>: permission bits, on macOS or Linux. GNU form first: on
# Linux `stat -f` means filesystem status and succeeds with the wrong output;
# on macOS `stat -c` fails and the BSD form answers.
mode_of() {
  stat -c '%a' "$1" 2>/dev/null || stat -f '%Lp' "$1"
}

# The push keys to send, one per line (server-deployment: Push credentials):
# refuses a folder or file open to group or others, more than one .p8, or an
# odd .p8 name. No folder: none (the notifier answers NO_CREDENTIALS).
push_keys() {
  [ -d "$PUSH_DIR" ] || return 0
  local m f p8=0
  m="$(mode_of "$PUSH_DIR")"
  [ "$m" = 700 ] || die "$PUSH_DIR has mode $m; push credentials need 700 (chmod 700 $PUSH_DIR)"
  for f in "$PUSH_DIR"/*; do
    [ -f "$f" ] || continue
    m="$(mode_of "$f")"
    [ "$m" = 600 ] || [ "$m" = 400 ] || die "$f has mode $m; push credentials need 600 (chmod 600 $f)"
  done
  [ ! -e "$PUSH_DIR/fcm-service-account.json" ] || echo "$PUSH_DIR/fcm-service-account.json"
  for f in "$PUSH_DIR"/AuthKey_*.p8; do
    [ -e "$f" ] || continue
    [[ "${f##*/}" =~ ^AuthKey_[A-Za-z0-9]{10}\.p8$ ]] || die "$f: name it AuthKey_<10-character key id>.p8, as Apple does"
    p8=$((p8 + 1))
    echo "$f"
  done
  [ "$p8" -le 1 ] || die "$PUSH_DIR has $p8 AuthKey_*.p8 files; keep exactly one"
}

# stage_push <staging> <key files>: the notifier's push.toml and the push keys,
# owner-only in the staging folder, never printed.
stage_push() {
  local staging="$1" files="$2" key
  "$RENDER" server-file push.toml | server "cat > '$staging/push.toml'"
  server "umask 077; mkdir '$staging/push'"
  while IFS= read -r key; do
    [ -n "$key" ] || continue
    server "umask 077; cat > '$staging/push/${key##*/}'" <"$key"
  done <<<"$files"
}

# The owner types the server id before anything is deleted.
# confirm_reset [config file]: the real server (default) or the review one.
confirm_reset() {
  local config="${1:-$HERE/config.toml}" id answer
  id="$(sed -n 's/^server_id = "\(.*\)"$/\1/p' "$config")"
  [ -n "$id" ] || die "no server_id in $config"
  if [ "$config" = "$HERE/config.toml" ]; then
    echo "RESET: this deletes the group on $SERVER (users, devices, keys, queued messages)." >&2
    echo "Every device has to re-join with a new invite. The pre-change step runs first." >&2
  else
    echo "REVIEW RESET: this deletes the store reviewers' server on $SERVER (not the real group)." >&2
    echo "It holds no real data. The review admin re-joins with a new invite." >&2
  fi
  printf 'Type the server id (%s) to go on: ' "$id" >&2
  IFS= read -r answer || true
  [ "$answer" = "$id" ] || die "not confirmed; nothing changed"
}

# The authority's public half to install, when its copy is verified; empty
# (and says why) otherwise.
authority_to_install() {
  if [ ! -s "$ROTATION_KEY" ]; then
    say "rotation authority: no $ROTATION_KEY (run deploy/relay/secrets.sh); deploying without one" >&2
  elif ! rotation_key_verified; then
    say "rotation authority: the copy must be verified first (deploy/relay/secrets.sh rotation-key show, store the line, then rotation-key verify); deploying without one" >&2
  else
    rotation_public
  fi
}

# pre_change: the owner's own step before a change that cannot be undone.
# Missing, not executable or failing, it stops the deploy before anything on
# the server changes.
pre_change() {
  [ -f "$PRE_CHANGE" ] && [ -x "$PRE_CHANGE" ] ||
    die "no executable pre-change step at $PRE_CHANGE; nothing changed"
  say "running the pre-change step"
  env SERVER="$SERVER" "$PRE_CHANGE" || die "the pre-change step failed; nothing on the server was changed"
}

# rotate_on_server <args...>: `vyajena-server rotate-tls <args>` as the service
# user, on the real server's config.
rotate_on_server() {
  local action="$1"
  shift
  server sudo -u vyajena /usr/local/bin/vyajena-server rotate-tls "$action" \
    --config /etc/vyajena/config.toml "$@"
}

# relay_pin: the SHA-256 of the key the relay presents for the real server, as
# the private hardening check (~/.vyajena-relay/check.sh) reads it.
relay_pin() {
  local relay
  relay="$(sed -n 's/^public_address = "\(.*\)"$/\1/p' <("$RENDER" server-config))"
  openssl s_client -connect "$relay" -alpn h2 </dev/null 2>/dev/null |
    openssl x509 -pubkey -noout 2>/dev/null |
    openssl pkey -pubin -outform der 2>/dev/null | openssl dgst -sha256 -r | cut -d' ' -f1
}

# The real server's id, from the rendered config.
real_server_id() {
  sed -n 's/^server_id = "\(.*\)"$/\1/p' <("$RENDER" server-config)
}

# server-deployment: Scripted TLS key rotation (design D6, D7). Nothing on the
# server changes before the gate passed; a refused statement leaves the current
# key in service.
rotate_tls() {
  local strand="${1:-}" status prepared spki seq id statement _
  rotation_key_verified ||
    die "the rotation authority's copy is not verified (deploy/relay/secrets.sh rotation-key verify); nothing changed"
  pre_change
  open_session
  say "checking that every active device can follow the new key"
  if ! status="$(rotate_on_server status ${strand:+--strand "$strand"})"; then
    printf '%s\n' "$status" >&2
    die "a device or link that is not ready would be stranded; nothing changed (ask its user to update and open the app, or name the user with --strand)"
  fi
  printf '%s\n' "$status" >&2
  if grep -q '^stranded' <<<"$status"; then
    say "the devices marked stranded will need a new invite after the rotation"
  fi
  prepared="$(rotate_on_server prepare)" || die "rotate-tls prepare failed; nothing changed"
  spki="$(sed -n 's/^spki_sha256=//p' <<<"$prepared")"
  seq="$(sed -n 's/^seq=//p' <<<"$prepared")"
  [[ "$spki" =~ ^[0-9a-f]{64}$ ]] && [[ "$seq" =~ ^[0-9]+$ ]] ||
    die "rotate-tls prepare printed no key hash and sequence; nothing changed"
  id="$(real_server_id)"
  [ -n "$id" ] || die "no server_id in the rendered config"
  say "signing rotation $seq for $id on this Mac"
  statement="$(local_server rotate-tls sign --key "$ROTATION_KEY" --server-id "$id" \
    --seq "$seq" --spki "$spki")" || die "signing failed; the current key stays"
  rotate_on_server commit "$statement" >/dev/null ||
    die "the server refused the statement; the current key stays"
  say "restarting vyajena.service on the new key"
  server sudo systemctl restart vyajena.service
  run_remote remote_wait_ready vyajena.service "$SERVER_PORT"
  for _ in $(seq 1 15); do
    if [ "$(relay_pin)" = "$spki" ]; then
      say "done: the relay presents the new key ${spki:0:16}… (rotation $seq)"
      return 0
    fi
    sleep 2
  done
  die "the relay does not present the new key ${spki:0:16}…; check with the private hardening check (~/.vyajena-relay/check.sh)"
}

main() {
  local build=yes rollback=no reset=no reset_review=no review_invite=no
  local rotate=no strand=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --rotate-tls) rotate=yes ;;
      --strand)
        [ $# -ge 2 ] || die "--strand needs <user@server>[,...]"
        strand="$2"
        shift
        ;;
      --no-build) build=no ;;
      --rollback) rollback=yes ;;
      --reset) reset=yes ;;
      --reset-review) reset_review=yes ;;
      --review-invite) review_invite=yes ;;
      -h | --help)
        sed -n '2,25p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
      *) die "unknown argument $1" ;;
    esac
    shift
  done

  case "${STATUS_DISPLAY:-}" in
    "" | piscreen) ;;
    *) die "STATUS_DISPLAY in server.conf is '$STATUS_DISPLAY'; use piscreen, or leave it empty for no status screen" ;;
  esac
  [ "$rollback" = no ] || { [ "$reset" = no ] && [ "$reset_review" = no ]; } ||
    die "--rollback and the resets do not mix"
  case "$(mkdir -p "$INVITE_DIR" && cd "$INVITE_DIR" && pwd)/" in
    "$REPO"/*) die "INVITE_DIR $INVITE_DIR is inside the repository; set it elsewhere" ;;
  esac
  [ -z "$strand" ] || [ "$rotate" = yes ] || die "--strand goes with --rotate-tls"
  if [ "$rotate" = yes ]; then
    [ "$build" = yes ] && [ "$rollback" = no ] && [ "$reset" = no ] &&
      [ "$reset_review" = no ] && [ "$review_invite" = no ] ||
      die "--rotate-tls runs alone (with --strand at most)"
    rotate_tls "$strand"
    return
  fi
  if [ "$review_invite" = yes ]; then
    [ "$build" = yes ] && [ "$rollback" = no ] && [ "$reset" = no ] && [ "$reset_review" = no ] ||
      die "--review-invite runs alone"
    open_session
    save_review_invite
    return
  fi
  # Fail before touching anything if the push keys are open to others or the
  # relay's settings are missing.
  local push_files
  push_files="$(push_keys)" || exit 1
  if [ -z "$push_files" ]; then
    say "no push keys in $PUSH_DIR: the notifier will send no push (NO_CREDENTIALS)"
  fi
  "$RENDER" server-config >/dev/null
  "$RENDER" server-tunnel >/dev/null
  "$RENDER" server-review-config >/dev/null
  if [ "$reset_review" = yes ]; then
    confirm_reset "$HERE/review.toml"
  fi
  if [ "$reset" = yes ]; then
    confirm_reset
    pre_change
  fi

  open_session
  if [ "$rollback" = yes ]; then
    say "rolling back to the previous binaries on $SERVER"
    local staging
    staging="$(server mktemp -d /tmp/vyajena-deploy.XXXXXX)"
    REMOTE_STAGING="$staging"
    stage_push "$staging" "$push_files"
    run_remote remote_rollback "$staging" "$SERVER_PORT" "$REVIEW_SERVER_PORT"
    server rm -rf "$staging"
    REMOTE_STAGING=""
    return
  fi

  if [ "$build" = yes ]; then
    say "building"
    "$HERE/build.sh"
  fi
  for f in "$BINARY" "$NOTIFY_BINARY" "$RATHOLE"; do
    [ -x "$f" ] || die "no $f; run deploy/server/build.sh"
    file -b "$f" | grep -q "ARM aarch64" || die "$f is not an aarch64 binary"
  done

  local staging
  staging="$(server mktemp -d /tmp/vyajena-deploy.XXXXXX)"
  REMOTE_STAGING="$staging"
  scp -q -o ControlPath="$CONTROL" "$BINARY" "$NOTIFY_BINARY" "$RATHOLE" \
    "$HERE/vyajena.service" "$HERE/vyajena-review.service" "$HERE/vyajena@.service" \
    "$HERE/vyajena-notify.service" "$HERE/vyajena-notify-chat.socket" \
    "$HERE/vyajena-notify-game.socket" \
    "$HERE/vyajena-status" "$HERE/vyajena-status.service" "$SERVER:$staging/"
  # The game referee daemon (game-referee design D1): additive, staged only when
  # REFEREE=yes. The binary comes from build.sh; its config has no secrets or
  # addresses (the first-run invite is owner-pasted on the box, never here).
  if [ "$REFEREE" = yes ]; then
    if [ -e "$REFEREED_BINARY" ]; then
      scp -q -o ControlPath="$CONTROL" "$REFEREED_BINARY" "$HERE/refereed.service" "$SERVER:$staging/"
      "$RENDER" refereed-config | server "cat > '$staging/refereed.toml'"
    else
      say "REFEREE=yes but $REFEREED_BINARY is missing; run deploy/server/build.sh (skipping refereed)"
    fi
  fi
  # The files that name addresses and ports are rendered from network.conf.
  local f
  for f in harden.sh nftables.conf vyajena-egress.service; do
    "$RENDER" server-file "$f" | server "cat > '$staging/$f'"
  done
  stage_push "$staging" "$push_files"
  "$RENDER" server-review-config | server "cat > '$staging/review.toml'"
  # Rendered from ~/.vyajena-relay/; tunnel.toml holds the token.
  "$RENDER" server-config | server "cat > '$staging/config.toml'"
  "$RENDER" server-tunnel | server "umask 077; cat > '$staging/tunnel.toml'"
  "$RENDER" server-tunnel-unit | server "cat > '$staging/vyajena-tunnel.service'"

  say "host setup"
  server sudo bash "$staging/harden.sh" base
  staged_step "$staging" sshd
  staged_step "$staging" firewall
  staged_step "$staging" address

  if [ "$reset" = yes ]; then
    say "resetting: deleting the group, then a fresh vyajena.service and the tunnel"
  else
    say "installing and restarting vyajena.service and vyajena-tunnel.service"
  fi
  # The extra instances (multi-server-instances design D4), "name:loopback" rows.
  local instances="" i
  if [ "${#INSTANCE_NAMES[@]}" -gt 0 ]; then
    for i in "${!INSTANCE_NAMES[@]}"; do
      instances="$instances${INSTANCE_NAMES[$i]}:${INSTANCE_LOOPBACKS[$i]} "
    done
  fi
  local authority
  authority="$(authority_to_install)" || die "cannot read the rotation authority's public key"
  run_remote remote_install "$staging" "$reset" "$reset_review" "${BLOB_DIR:-}" \
    "$SERVER_PORT" "$REVIEW_SERVER_PORT" "$EGRESS_PORT" "$instances" "$authority" | divert_invite
  say "status display"
  run_remote remote_status_display "$staging" "${STATUS_DISPLAY:-}" "${BLOB_DIR:-}"
  if [ "$REFEREE" = yes ]; then
    say "game referee daemon (refereed)"
    run_remote remote_refereed "$staging" "$REFEREE"
  fi
  server rm -rf "$staging"
  REMOTE_STAGING=""
  say "done; check with the private hardening check (~/.vyajena-relay/check.sh)"
  say "review server: deploy/server/deploy.sh --review-invite saves its reusable admin invite"
}

# Sourced (the tests load its functions), it only defines them.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
