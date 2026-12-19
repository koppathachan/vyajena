# shellcheck shell=bash
# The owner's TLS rotation authority on the Mac (change tls-key-rotation, design
# D2, D7), sourced by deploy.sh and the private hardening check (~/.vyajena-relay/check.sh).
# The key is made by
# deploy/relay/secrets.sh in the settings folder; it counts only once its backup
# was verified (tls-rotation.key.verified holds the key file's SHA-256).
#
# LOCAL_SERVER_BIN names a server binary built for the Mac; without it the
# commands run through `cargo run -p server`. Only `rotate-tls sign` and
# `rotate-tls public` run here; the private key never leaves the Mac.

ROTATION_KEY="${RELAY_SECRETS:-$HOME/.vyajena-relay}/tls-rotation.key"
ROTATION_MARKER="$ROTATION_KEY.verified"

# local_server <args...>: the server binary on the Mac.
local_server() {
  if [ -n "${LOCAL_SERVER_BIN:-}" ]; then
    "$LOCAL_SERVER_BIN" "$@"
  else
    cargo run -q --manifest-path "$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)/Cargo.toml" \
      -p server -- "$@"
  fi
}

# rotation_key_verified: the key exists and its backup was verified.
rotation_key_verified() {
  [ -s "$ROTATION_KEY" ] && [ -s "$ROTATION_MARKER" ] &&
    [ "$(cat "$ROTATION_MARKER")" = "$(openssl dgst -sha256 -r "$ROTATION_KEY" | cut -d' ' -f1)" ]
}

# rotation_public: the authority's public key, 64 hex digits.
rotation_public() {
  local_server rotate-tls public --key "$ROTATION_KEY"
}

# cert_carries_authority <host:port> <public hex>: the certificate presented
# there carries that authority (the key's DER OCTET STRING, 04 20 <key>).
cert_carries_authority() {
  local der
  der="$(openssl s_client -connect "$1" -alpn h2 </dev/null 2>/dev/null |
    openssl x509 -outform der 2>/dev/null | od -An -tx1 | tr -d ' \n')"
  [ -n "$der" ] && [[ "$der" == *"0420$2"* ]]
}
