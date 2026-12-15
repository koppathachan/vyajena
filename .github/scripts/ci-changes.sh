#!/usr/bin/env bash
# Which CI checks a change needs (ci-release design D16). Prints GitHub step
# outputs, one per check:
#
#   proto=true|false     buf lint and breaking
#   rust=true|false      cargo build and test
#   flutter=true|false   flutter analyze and test
#   lint=true|false      cargo fmt, clippy and openspec validate
#
#   CI_BASE=<commit or ref> ci-changes.sh    compares CI_BASE...HEAD
#
# With no usable CI_BASE (a new branch, a first push) every check runs: when
# in doubt, test. ci.yml itself turns every check on.
#
# A docs- or version-only change (e.g. a release PR that bumps
# app/pubspec.yaml and edits Markdown) needs none of them: the release
# workflows build and test on the tag. A real dependency change also moves
# app/pubspec.lock, which does run flutter.
set -euo pipefail

all() { printf 'proto=true\nrust=true\nflutter=true\nlint=true\n'; exit 0; }

base="${CI_BASE:-}"
if [ -z "$base" ] || [ "$base" = 0000000000000000000000000000000000000000 ] ||
  ! git rev-parse -q --verify "$base^{commit}" >/dev/null; then
  echo "ci-changes: no base commit; running every check" >&2
  all
fi

proto=false rust=false flutter=false lint=false
while IFS= read -r path; do
  case "$path" in
    .github/workflows/ci.yml | .github/scripts/ci-changes.sh) all ;;
  esac
  case "$path" in
    proto/* | buf.yaml | buf.lock) proto=true ;;
  esac
  case "$path" in
    # The crates, the committed protos they are generated from, and deploy/
    # (server/tests read deploy/server and deploy/relay scripts). fmt and
    # clippy cover the whole workspace, so any Rust change runs lint too.
    Cargo.toml | Cargo.lock | rust-toolchain* | .cargo/* | protocol/* | server/* | \
      client/* | bridge/* | pbgen/* | proto/* | deploy/*) rust=true lint=true ;;
  esac
  case "$path" in
    # A bare version bump touches only app/pubspec.yaml and needs no flutter
    # job; a real dependency change also moves app/pubspec.lock (app/*).
    app/pubspec.yaml) ;;
    app/*) flutter=true ;;
  esac
  case "$path" in
    openspec/*) lint=true ;;
  esac
done < <(git diff --name-only "$base...HEAD")

echo "ci-changes: proto=$proto rust=$rust flutter=$flutter lint=$lint" >&2
printf 'proto=%s\nrust=%s\nflutter=%s\nlint=%s\n' "$proto" "$rust" "$flutter" "$lint"
