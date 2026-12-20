#!/usr/bin/env bash
# Makes the relay's secrets on the Mac, once (relay: Relay secrets; design D6):
#
#   deploy/relay/secrets.sh     -> ~/.vyajena-relay/ (0700, files 0600)
#
#   token                the rathole service token (64 hex digits)
#   review-token         the review server's service token (review-server)
#   noise.key noise.pub  the relay's X25519 Noise key pair (base64, raw 32 bytes);
#                        the server pins noise.pub
#   ssh_ed25519(.pub)    the only key the relay VM accepts, over IAP
#   tls-rotation.key     the server's TLS rotation authority (change
#                        tls-key-rotation, design D2): one line,
#                        vyajena-rotation-key-v1:<base64url of a 32-byte seed>.
#                        It cannot be made again: keep a proven copy.
#
# Idempotent: existing files are kept. Prints file names, never their contents.
# Keep a copy of the folder in the password manager. RELAY_SECRETS overrides
# the folder; it must be outside the repository.
#
# The rotation authority's copy, checked by the owner only:
#
#   deploy/relay/secrets.sh rotation-key show     print the line, to a terminal only,
#                                                 for the password manager
#   deploy/relay/secrets.sh rotation-key verify   paste the stored line back (no
#                                                 echo); on a match records
#                                                 tls-rotation.key.verified
#   deploy/relay/secrets.sh rotation-key restore  paste the stored line (no echo)
#                                                 to write tls-rotation.key on a
#                                                 new machine
#
# The line is never an argument, an environment variable or a log entry. deploy.sh
# installs the authority's public half on the server only once verified.
set -euo pipefail

readonly SECRETS="${RELAY_SECRETS:-$HOME/.vyajena-relay}"

die() {
  echo "secrets.sh: $*" >&2
  exit 1
}

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
readonly KEY_PREFIX="vyajena-rotation-key-v1:"
umask 077
mkdir -p "$SECRETS"
chmod 0700 "$SECRETS"
dir="$(cd "$SECRETS" && pwd)"
case "$dir/" in
  "$repo"/*) die "$dir is inside the repository; set RELAY_SECRETS elsewhere" ;;
esac

key="$dir/tls-rotation.key"
marker="$dir/tls-rotation.key.verified"

# sha256_of <file>: the SHA-256 the verified marker holds.
sha256_of() {
  openssl dgst -sha256 -r "$1" | cut -d' ' -f1
}

# read_pasted: one pasted line from the terminal (or stdin), without echo.
read_pasted() {
  local line=""
  echo "Paste the stored line (vyajena-rotation-key-v1:...) and press Enter:" >&2
  IFS= read -rs line || true
  echo >&2
  line="${line//[[:space:]]/}"
  printf '%s' "$line"
}

rotation_key() {
  local line
  case "${1:-}" in
    show)
      [ -s "$key" ] || die "no $key; run deploy/relay/secrets.sh first"
      [ -t 1 ] || die "rotation-key show prints the key to a terminal only, never to a pipe or a file"
      echo "Store this line in your password manager as a secure note, then run rotation-key verify:" >&2
      cat "$key"
      ;;
    verify)
      [ -s "$key" ] || die "no $key; run deploy/relay/secrets.sh first"
      line="$(read_pasted)"
      if [ -n "$line" ] && [ "$line" = "$(tr -d '[:space:]' <"$key")" ]; then
        sha256_of "$key" >"$marker"
        chmod 0600 "$marker"
        echo "secrets.sh: the stored copy matches tls-rotation.key; recorded (deploy installs the authority now)"
      else
        die "the pasted line does not match tls-rotation.key; nothing recorded"
      fi
      ;;
    restore)
      [ ! -e "$key" ] || die "$key exists; move it away first"
      line="$(read_pasted)"
      [[ "$line" =~ ^vyajena-rotation-key-v1:[A-Za-z0-9_-]{43}$ ]] ||
        die "that is not a vyajena-rotation-key-v1 line; nothing written"
      printf '%s\n' "$line" >"$key"
      chmod 0600 "$key"
      # The line came from the stored copy: that copy is proven.
      sha256_of "$key" >"$marker"
      chmod 0600 "$marker"
      echo "secrets.sh: restored $key from the stored copy"
      ;;
    *) die "usage: secrets.sh rotation-key show|verify|restore" ;;
  esac
}

if [ "${1:-}" = rotation-key ]; then
  rotation_key "${2:-}"
  exit 0
fi
[ $# -eq 0 ] || die "unknown argument $1"

made=""
if [ ! -s "$key" ]; then
  # 32 random bytes, base64url without padding: 43 characters.
  printf '%s%s\n' "$KEY_PREFIX" "$(openssl rand 32 | base64 | tr '+/' '-_' | tr -d '=\n')" >"$key"
  made="$made tls-rotation.key"
fi

if [ ! -s "$dir/token" ]; then
  openssl rand -hex 32 >"$dir/token"
  made="$made token"
fi

if [ ! -s "$dir/review-token" ]; then
  openssl rand -hex 32 >"$dir/review-token"
  made="$made review-token"
fi

if [ ! -s "$dir/noise.key" ]; then
  [ ! -e "$dir/noise.pub" ] || die "noise.pub exists without noise.key; move it away first"
  pem="$(mktemp "$dir/.noise.XXXXXX")"
  openssl genpkey -algorithm X25519 -out "$pem"
  # The last 32 bytes of the DER encodings are the raw keys rathole wants.
  openssl pkey -in "$pem" -outform DER | tail -c 32 | base64 >"$dir/noise.key"
  openssl pkey -in "$pem" -pubout -outform DER | tail -c 32 | base64 >"$dir/noise.pub"
  rm -f "$pem"
  made="$made noise.key noise.pub"
fi
[ -s "$dir/noise.pub" ] || die "noise.key exists without noise.pub"

if [ ! -s "$dir/ssh_ed25519" ]; then
  ssh-keygen -q -t ed25519 -N '' -C vyajena-relay -f "$dir/ssh_ed25519"
  made="$made ssh_ed25519 ssh_ed25519.pub"
fi

find "$dir" -type f -exec chmod 0600 {} +
if [ -n "$made" ]; then
  echo "secrets.sh: made$made in $dir (copy the folder into the password manager)"
else
  echo "secrets.sh: $dir already holds every secret; nothing changed"
fi
if [ ! -s "$marker" ] || [ "$(cat "$marker")" != "$(sha256_of "$key")" ]; then
  echo "secrets.sh: keep a copy of the TLS rotation authority: secrets.sh rotation-key show, store the line, then secrets.sh rotation-key verify"
fi
