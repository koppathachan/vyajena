# Loads the deployment's real network settings (change generic-deployment).
# Sourced, not run, by deploy/relay/*.sh and deploy/server/*.sh. The values are
# in ~/.vyajena-relay/network.conf (RELAY_SECRETS overrides the folder), made
# from deploy/network.conf.example: the repository never holds the real ones.
# SERVER=user@host in the environment overrides the file's SERVER.
# shellcheck shell=bash

NETWORK_CONF="${RELAY_SECRETS:-$HOME/.vyajena-relay}/network.conf"
if [ ! -f "$NETWORK_CONF" ]; then
  echo "no $NETWORK_CONF: copy deploy/network.conf.example there and set your own values" >&2
  exit 1
fi
_env_server="${SERVER:-}"
# shellcheck source=network.conf.example
. "$NETWORK_CONF"
[ -z "$_env_server" ] || SERVER="$_env_server"
unset _env_server
for _key in SERVER HOME_LAN ROUTER ADMIN_USERNAME SERVER_PORT REVIEW_SERVER_PORT EGRESS_PORT \
  TUNNEL_PORT REVIEW_PORT SUBNET_RANGE IAP_RANGE; do
  if [ -z "${!_key:-}" ]; then
    echo "$NETWORK_CONF has no $_key (see deploy/network.conf.example)" >&2
    exit 1
  fi
done
unset _key

# Other programs that share the host and may listen on 127.0.0.1 only
# (LOOPBACK_NEIGHBOURS, space-separated process names as ss shows them).
LOOPBACK_NEIGHBOURS="${LOOPBACK_NEIGHBOURS:-}"
for _name in $LOOPBACK_NEIGHBOURS; do
  if ! [[ "$_name" =~ ^[A-Za-z0-9._-]+$ ]]; then
    echo "$NETWORK_CONF: LOOPBACK_NEIGHBOURS entry '$_name' is not a process name" >&2
    exit 1
  fi
done
unset _name

# Extra named instances (multi-server-instances design D4): the optional
# INSTANCES list of "name:loopback_port:relay_port" rows, parsed into three
# parallel indexed arrays (bash 3.2 has no associative arrays, like the macOS
# shell the deploy tests run under) that the deploy and check scripts loop over by
# index. The legacy real and review servers are not in it; it is empty on a host
# that runs only them.
INSTANCES="${INSTANCES:-}"
# shellcheck disable=SC2034 # read by the scripts that source this file
INSTANCE_NAMES=()
INSTANCE_LOOPBACKS=()
# shellcheck disable=SC2034 # read by the scripts that source this file
INSTANCE_PUBLICS=()
_used_ports=" $SERVER_PORT $REVIEW_SERVER_PORT $EGRESS_PORT $TUNNEL_PORT $REVIEW_PORT "
_used_names=" "
for _row in $INSTANCES; do
  IFS=: read -r _name _loopback _public _extra <<<"$_row"
  if [ -n "${_extra:-}" ] || [ -z "${_public:-}" ]; then
    echo "$NETWORK_CONF: INSTANCES row '$_row' is not name:loopback_port:relay_port" >&2
    exit 1
  fi
  if ! [[ "$_name" =~ ^[a-z][a-z0-9-]*$ ]]; then
    echo "$NETWORK_CONF: instance name '$_name' is not lowercase [a-z][a-z0-9-]*" >&2
    exit 1
  fi
  case "$_name" in
    review | tunnel | egress | status)
      echo "$NETWORK_CONF: instance name '$_name' is reserved" >&2
      exit 1
      ;;
  esac
  case "$_used_names" in
    *" $_name "*)
      echo "$NETWORK_CONF: instance '$_name' is listed twice" >&2
      exit 1
      ;;
  esac
  _used_names="$_used_names$_name "
  for _p in "$_loopback" "$_public"; do
    if ! [[ "$_p" =~ ^[0-9]+$ ]] || [ "$_p" -lt 1 ] || [ "$_p" -gt 65535 ]; then
      echo "$NETWORK_CONF: instance '$_name' port '$_p' is not 1-65535" >&2
      exit 1
    fi
    case "$_used_ports" in
      *" $_p "*)
        echo "$NETWORK_CONF: port $_p ('$_name') clashes with another instance or a fixed port" >&2
        exit 1
        ;;
    esac
    _used_ports="$_used_ports$_p "
  done
  INSTANCE_NAMES+=("$_name")
  INSTANCE_LOOPBACKS+=("$_loopback")
  INSTANCE_PUBLICS+=("$_public")
done
unset _row _name _loopback _public _extra _p _used_ports _used_names

# shellcheck disable=SC2034 # used by the scripts that source this file
SERVER_ADDRESS="${SERVER#*@}"
