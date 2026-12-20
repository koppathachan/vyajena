#!/usr/bin/env bash
# shellcheck disable=SC2153 # the ports are set by network.sh
# Stands up a new isolated vyajena2 server instance on the server over SSH
# (multi-server-instances design D5). Host access is the only authority: there is
# no network, API or RPC path to create an instance. Run on the Mac from anywhere
# in the repo:
#
#   deploy/server/provision.sh <name> <server_id> [admin_username] [display name]
#
# <name> is lowercase [a-z][a-z0-9-]* and becomes the instance's user
# (vyajena-<name>), data dir (/var/lib/vyajena-<name>), config
# (/etc/vyajena/<name>/config.toml) and unit (vyajena@<name>.service). <server_id>
# is the part after "@" in the instance's user ids: a DNS name the instance's
# operator holds, globally unique so servers can federate later (design D6);
# provision refuses one another local instance already uses. [admin_username]
# defaults to <name>; the instance admin is admin_username@server_id, created by
# the bootstrap invite minted at first start (saved to an owner-only file in
# INVITE_DIR, never printed, like deploy.sh --reset). [display name] is the
# instance's optional human-readable name ("Family"), at most 40 characters.
#
# The instance is fully isolated: its own server_id, SQLite database, keys,
# config, system user and the vyajena@.service sandbox. A crash or process-level
# compromise stays contained to it. The host root can still read any co-located
# instance's database and keys (one box is one host trust domain,
# multi-server-instances: One box is one host trust domain); co-locating several
# admins' instances assumes they trust the host.
#
# provision appends the instance to ~/.vyajena-relay/network.conf (INSTANCES) with
# auto-assigned loopback and relay ports (override with --loopback <port> and
# --public <port>), and prints the owner-run relay steps needed to make the
# instance reachable from outside. It NEVER runs gcloud or changes the relay
# itself: the public port and tunnel are wired by the owner with the relay tooling
# (deploy/relay/), which touches GCP and is owner-gated.
#
# SERVER=user@host overrides the target (default: SERVER in
# ~/.vyajena-relay/network.conf). The login needs passwordless sudo.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
# The real addresses and ports, and the INSTANCES already configured.
# shellcheck source=../network.sh
. "$HERE/../network.sh"
readonly SERVER
REPO="$(cd "$HERE/../.." && pwd)"
RENDER="$REPO/deploy/relay/render.sh"
NETWORK_CONF="${RELAY_SECRETS:-$HOME/.vyajena-relay}/network.conf"
INVITE_DIR="${INVITE_DIR:-${RELAY_SECRETS:-$HOME/.vyajena-relay}/invites}"
readonly HERE REPO RENDER NETWORK_CONF INVITE_DIR

die() {
  echo "provision.sh: $*" >&2
  exit 1
}

say() {
  echo "==> $*" >&2
}

CONTROL="$(mktemp -u "${TMPDIR:-/tmp}/vyajena-provision.XXXXXX")"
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

# The staging folder on the server while provisioning runs; an early exit
# removes it too.
REMOTE_STAGING=""

close_session() {
  if [ -n "$REMOTE_STAGING" ]; then
    ssh -o ControlPath="$CONTROL" "$SERVER" rm -rf -- "$REMOTE_STAGING" 2>/dev/null || true
    REMOTE_STAGING=""
  fi
  ssh -o ControlPath="$CONTROL" -O exit "$SERVER" 2>/dev/null || true
}

# --- run on the server as root (sent with declare -f) ----------------------------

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

# The pin and, on a first start, the bootstrap invite line, each prefixed with
# "<name>: " so provision.sh's divert_invite can find it.
remote_report() {
  local since="$1" first="$2" unit="$3" label="$4" log
  log="$(journalctl -u "$unit" -o cat --no-pager --since "@$since")"
  {
    grep -m1 "TLS key pin" <<<"$log" | grep -o 'tls_spki_sha256=[0-9a-f]*' || true
    if [ "$first" = yes ]; then
      echo "First start. The bootstrap invite (once; copy the payload to the admin's first device):"
      grep "bootstrap admin invite created" <<<"$log" || echo "(none logged: see journalctl -u $unit)"
    fi
  } | sed "s/^/$label: /"
}

# Provisions the instance: its user, data dir, config and unit, then enables and
# starts vyajena@<name>.service. Refuses a config with a [review] table.
remote_provision() {
  set -euo pipefail
  local staging="$1" name="$2" loopback_port="$3"
  local user="vyajena-$name" dir="/var/lib/vyajena-$name" conf="/etc/vyajena/$name" first since
  if grep -q '^\[review\]' "$staging/config.toml"; then
    echo "refusing: the rendered config for $name has a [review] table (a new instance is never a review server)" >&2
    return 1
  fi
  if [ -e "$conf/config.toml" ]; then
    echo "refusing: $conf/config.toml already exists; $name is already provisioned" >&2
    return 1
  fi
  if ! getent passwd "$user" >/dev/null; then
    useradd --system --no-create-home --shell /usr/sbin/nologin "$user"
  fi
  install -d -m 0755 -o root -g root /etc/vyajena "$conf"
  install -m 0644 -o root -g root "$staging/config.toml" "$conf/config.toml"
  # The state dir: systemd would make it 0700 for the user at first start; make it
  # now so the keys the server writes land owner-only from the first byte.
  install -d -m 0700 -o "$user" -g "$user" "$dir"
  install -m 0644 -o root -g root "$staging/vyajena@.service" /etc/systemd/system/vyajena@.service
  systemctl daemon-reload
  if [ -e "$dir/keys" ]; then first=no; else first=yes; fi
  systemctl enable --quiet "vyajena@$name.service"
  since="$(date +%s)"
  systemctl restart "vyajena@$name.service"
  remote_wait_ready "vyajena@$name.service" "$loopback_port"
  remote_report "$since" "$first" "vyajena@$name.service" "$name"
}

run_remote() {
  local fn="$1"
  shift
  { declare -f remote_wait_ready remote_report "$fn"
    printf '%s' "$fn"; printf ' %q' "$@"; echo; } |
    server sudo bash -s
}

# Saves a bootstrap-invite line to an owner-only file instead of printing it
# (like deploy.sh). Everything else is passed through.
divert_invite() {
  local line file
  while IFS= read -r line; do
    if [[ "$line" == *"bootstrap admin invite created"* ]]; then
      file="$INVITE_DIR/instance-bootstrap-invite-${NAME}-$(date -u +%Y%m%dT%H%M%SZ).txt"
      (umask 077; mkdir -p "$INVITE_DIR"; : >>"$file")
      printf '%s\n' "$line" >>"$file"
      echo "instance $NAME: bootstrap invite saved to $file (owner only; paste its payload on $NAME's admin device)"
    else
      printf '%s\n' "$line"
    fi
  done
}

# The highest loopback/relay port already spoken for, so auto-assigned ones do not
# clash with the fixed ports or another instance.
highest_port() {
  local p max=0 i
  for p in "$SERVER_PORT" "$REVIEW_SERVER_PORT" "$EGRESS_PORT" "$TUNNEL_PORT" "$REVIEW_PORT"; do
    [ "$p" -gt "$max" ] && max="$p"
  done
  if [ "${#INSTANCE_NAMES[@]}" -gt 0 ]; then
    for i in "${!INSTANCE_NAMES[@]}"; do
      [ "${INSTANCE_LOOPBACKS[$i]}" -gt "$max" ] && max="${INSTANCE_LOOPBACKS[$i]}"
      [ "${INSTANCE_PUBLICS[$i]}" -gt "$max" ] && max="${INSTANCE_PUBLICS[$i]}"
    done
  fi
  echo "$max"
}

main() {
  local name="" server_id="" admin="" display_name="" loopback="" public=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --loopback) loopback="${2:-}"; shift ;;
      --public) public="${2:-}"; shift ;;
      -h | --help)
        sed -n '2,42p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
        exit 0
        ;;
      -*) die "unknown option $1" ;;
      *)
        if [ -z "$name" ]; then name="$1"
        elif [ -z "$server_id" ]; then server_id="$1"
        elif [ -z "$admin" ]; then admin="$1"
        elif [ -z "$display_name" ]; then display_name="$1"
        else die "too many arguments: $1"
        fi
        ;;
    esac
    shift
  done
  [ -n "$name" ] && [ -n "$server_id" ] || die "usage: provision.sh <name> <server_id> [admin_username] [display name]"
  [ -n "$admin" ] || admin="$name"
  [[ "$name" =~ ^[a-z][a-z0-9-]*$ ]] || die "name '$name' is not lowercase [a-z][a-z0-9-]*"
  case "$name" in
    review | tunnel | egress | status) die "name '$name' is reserved" ;;
  esac
  [[ "$server_id" =~ ^[a-z0-9]([a-z0-9.-]*[a-z0-9])?$ ]] || die "server_id '$server_id' is not a DNS name"
  [[ "$admin" =~ ^[a-zA-Z0-9_]+$ ]] || die "admin_username '$admin' is not a plain username"
  [ "${#display_name}" -le 40 ] || die "display name is over 40 characters"
  [[ ! "$display_name" =~ [[:cntrl:]\"\\] ]] || die "display name has a control character, quote or backslash"
  local existing_name
  if [ "${#INSTANCE_NAMES[@]}" -gt 0 ]; then
    for existing_name in "${INSTANCE_NAMES[@]}"; do
      [ "$existing_name" != "$name" ] || die "instance '$name' is already in $NETWORK_CONF"
    done
  fi
  case "$(mkdir -p "$INVITE_DIR" && cd "$INVITE_DIR" && pwd)/" in
    "$REPO"/*) die "INVITE_DIR $INVITE_DIR is inside the repository; set it elsewhere" ;;
  esac

  # Ports: auto-assign the next two free ones unless the owner named them. The
  # sourced network.sh already rejects a clash among the configured instances; we
  # also keep the two new ports off every port this file knows.
  local used=" $SERVER_PORT $REVIEW_SERVER_PORT $EGRESS_PORT $TUNNEL_PORT $REVIEW_PORT "
  local n i
  if [ "${#INSTANCE_NAMES[@]}" -gt 0 ]; then
    for i in "${!INSTANCE_NAMES[@]}"; do
      used="$used${INSTANCE_LOOPBACKS[$i]} ${INSTANCE_PUBLICS[$i]} "
    done
  fi
  if [ -z "$loopback" ] || [ -z "$public" ]; then
    local next
    next="$(highest_port)"
    [ -z "$loopback" ] && loopback=$((next + 1))
    [ -z "$public" ] && public=$((next + 2))
  fi
  for n in "$loopback" "$public"; do
    [[ "$n" =~ ^[0-9]+$ ]] && [ "$n" -ge 1 ] && [ "$n" -le 65535 ] || die "port '$n' is not 1-65535"
    case "$used" in *" $n "*) die "port $n is already in use by another instance or a fixed port" ;; esac
    used="$used$n "
  done
  [ "$loopback" != "$public" ] || die "the loopback and relay ports must differ"

  # Render the instance config from the environment, refusing a [review] table.
  local rendered
  rendered="$(INSTANCE_SERVER_ID="$server_id" INSTANCE_ADMIN="$admin" \
    INSTANCE_LOOPBACK_PORT="$loopback" INSTANCE_PUBLIC_PORT="$public" \
    INSTANCE_DISPLAY_NAME="$display_name" \
    "$RENDER" instance-config "$name")" || die "could not render the instance config"
  grep -q '^\[review\]' <<<"$rendered" && die "the rendered config has a [review] table; a new instance is never a review server"

  open_session
  # A server_id is globally unique: refuse one any co-located instance already
  # uses (its own config or another's).
  local existing
  existing="$(server "grep -rhs '^server_id' /etc/vyajena/ 2>/dev/null" |
    sed -n 's/^server_id = "\(.*\)"$/\1/p' || true)"
  if grep -qxF "$server_id" <<<"$existing"; then
    die "server_id '$server_id' is already used by a co-located instance"
  fi
  if server "test -e /etc/vyajena/$name/config.toml"; then
    die "$SERVER already has /etc/vyajena/$name/config.toml; instance '$name' exists"
  fi

  local staging
  staging="$(server mktemp -d /tmp/vyajena-provision.XXXXXX)"
  REMOTE_STAGING="$staging"
  server "umask 022; cat > '$staging/config.toml'" <<<"$rendered"
  scp -q -o ControlPath="$CONTROL" "$HERE/vyajena@.service" "$SERVER:$staging/vyajena@.service"

  export NAME="$name"
  say "provisioning instance '$name' (server_id $server_id, loopback $loopback, relay $public) on $SERVER"
  run_remote remote_provision "$staging" "$name" "$loopback" | divert_invite
  server rm -rf "$staging"
  REMOTE_STAGING=""

  # Record the instance in the owner's network.conf so deploy.sh and
  # the private hardening check (~/.vyajena-relay/check.sh) pick it up. The repository's copy stays a placeholder.
  if [ -f "$NETWORK_CONF" ] && ! grep -q "^INSTANCES=" "$NETWORK_CONF"; then
    printf 'INSTANCES=\n' >>"$NETWORK_CONF"
  fi
  if [ -f "$NETWORK_CONF" ]; then
    local row="$name:$loopback:$public"
    local current
    current="$(sed -n 's/^INSTANCES="\{0,1\}\(.*\)/\1/p' "$NETWORK_CONF" | sed 's/"$//')"
    if [ -n "$current" ]; then current="$current $row"; else current="$row"; fi
    local tmp
    tmp="$(mktemp)"
    sed "s|^INSTANCES=.*|INSTANCES=\"$current\"|" "$NETWORK_CONF" >"$tmp"
    cat "$tmp" >"$NETWORK_CONF"
    rm -f "$tmp"
    say "recorded $row in $NETWORK_CONF"
  else
    say "no $NETWORK_CONF: add INSTANCES=\"$name:$loopback:$public\" to it by hand"
  fi

  say "done. Next, to make '$name' reachable from outside (owner-gated, touches GCP):"
  say "  1. add the relay service + firewall rule for port $public (deploy/relay/)"
  say "  2. deploy/relay/deploy.sh   and   deploy/server/deploy.sh --no-build"
  say "  3. the private hardening check (~/.vyajena-relay/check.sh)   (it now covers '$name' too)"
}

main "$@"
