#!/usr/bin/env bash
# Builds the server for aarch64 Linux on the Mac (server-deployment design D2):
# a release build in a linux/arm64 Debian bookworm container, so the binary
# needs only glibc 2.34+ and the server needs no toolchain.
#
#   deploy/server/build.sh        -> target/server/{vyajena-server,vyajena-notify,refereed,rathole}
#
# vyajena-notify (the push notifier, change notifier-service) holds the push keys;
# deploy.sh always installs it.
#
# refereed (the game referee daemon, game-referee design D1) is built from the
# same workspace and container; deploy.sh installs it only when REFEREE=yes.
# rathole (the tunnel, relay design D3) is the pinned version from crates.io,
# built by deploy/relay/build.sh arm64 in its own container.
set -euo pipefail

# Same Rust as the Mac; bookworm's glibc (2.36) is older than the server's (2.41).
readonly IMAGE="rust:1.96-bookworm"
# The Docker VM has 8 GB; more parallel jobs ran it out of memory once.
readonly JOBS=4

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
out="$repo/target/server/vyajena-server"

if ! docker info >/dev/null 2>&1; then
  echo "Starting Docker Desktop..." >&2
  open -a Docker
  for _ in $(seq 1 60); do
    docker info >/dev/null 2>&1 && break
    sleep 2
  done
  docker info >/dev/null 2>&1 || { echo "Docker is not running" >&2; exit 1; }
fi

docker run --rm --platform linux/arm64 \
  -v "$repo":/work -w /work \
  -v vyajena-cargo-registry:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR=/work/target/linux-arm64 \
  "$IMAGE" \
  cargo build --release --locked -p server -p notifier -p refereed -j "$JOBS"

mkdir -p "$(dirname "$out")"
install -m 0755 "$repo/target/linux-arm64/release/server" "$out"
install -m 0755 "$repo/target/linux-arm64/release/vyajena-notify" "$(dirname "$out")/vyajena-notify"
install -m 0755 "$repo/target/linux-arm64/release/refereed" "$(dirname "$out")/refereed"
file "$out" "$(dirname "$out")/vyajena-notify" "$(dirname "$out")/refereed"
shasum -a 256 "$out" "$(dirname "$out")/vyajena-notify" "$(dirname "$out")/refereed"

"$repo/deploy/relay/build.sh" arm64
