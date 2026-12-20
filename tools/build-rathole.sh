#!/usr/bin/env bash
# Builds the pinned rathole from its crates.io source in a Linux container on
# the Mac, with rathole's own Cargo.lock (--locked):
#
#   tools/build-rathole.sh          linux/amd64 -> target/relay/rathole
#   tools/build-rathole.sh arm64    linux/arm64 -> target/server/rathole
set -euo pipefail

readonly RATHOLE_VERSION=0.5.0
readonly RATHOLE_FEATURES=server,client,noise
readonly RATHOLE_IMAGE=rust:1.79-bookworm
repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"

case "${1:-amd64}" in
  amd64) arch=amd64 out="$repo/target/relay/rathole" ;;
  arm64) arch=arm64 out="$repo/target/server/rathole" ;;
  *) echo "usage: build.sh [amd64|arm64]" >&2; exit 1 ;;
esac

if ! docker info >/dev/null 2>&1; then
  echo "Starting Docker Desktop..." >&2
  open -a Docker
  for _ in $(seq 1 60); do
    docker info >/dev/null 2>&1 && break
    sleep 2
  done
  docker info >/dev/null 2>&1 || { echo "Docker is not running" >&2; exit 1; }
fi

docker run --rm --platform "linux/$arch" \
  -v "$repo/target":/work/target \
  -v vyajena-cargo-registry:/usr/local/cargo/registry \
  -e CARGO_TARGET_DIR="/work/target/rathole-build-$arch" \
  "$RATHOLE_IMAGE" \
  cargo install "rathole@$RATHOLE_VERSION" --locked --no-default-features \
  --features "$RATHOLE_FEATURES" --root "/work/target/rathole-$arch" --force -j 4

mkdir -p "$(dirname "$out")"
install -m 0755 "$repo/target/rathole-$arch/bin/rathole" "$out"
file "$out"
shasum -a 256 "$out"
