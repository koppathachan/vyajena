#!/usr/bin/env bash
# Which CI checks a change needs (ci-release design D16, test-pyramid D1).
# Prints GitHub step outputs:
#
#   proto=true|false     buf lint and breaking
#   rust=true|false      cargo build and test of the crates below
#   crates=<names>       the workspace crates to test, space-separated
#   flutter=true|false   flutter analyze and test
#   lint=true|false      cargo fmt, clippy and openspec validate
#
#   CI_BASE=<commit or ref> ci-changes.sh    compares CI_BASE...HEAD
#   CI_PATHS=<newline-separated paths> ci-changes.sh    uses these paths
#
# A crate is tested when its own files change, when a declared input of its
# tests changes (INPUTS below), or when a crate it depends on changed: the
# dependencies come from the members' Cargo.toml path dependencies, dev ones
# included, since client and bridge tests start the server. A workspace file
# tests every crate. With no usable CI_BASE every check runs: when in doubt,
# test.
#
# A docs- or version-only change (e.g. a release PR that bumps
# app/pubspec.yaml and edits Markdown) needs none of them: the release
# workflows build and test on the tag.
set -euo pipefail

# Repo paths outside a crate that its tests read (test-pyramid: Test inputs
# outside a crate are declared). server/tests/server/test_inputs.rs fails when
# a test reads a path that is neither declared here nor inside a crate the
# reader depends on. One line per crate: "<crate> <path prefix>...".
INPUTS='
server openspec/specs/ proto/ .gitignore .github/scripts/
client bridge/src/api refereed/
bridge app/pubspec.yaml
'

root="$(git rev-parse --show-toplevel)"

members() {
  [ -f "$root/Cargo.toml" ] || return 0
  sed -n 's/^members *= *\[\(.*\)\]/\1/p' "$root/Cargo.toml" | tr -d '" ' | tr ',' '\n'
}

# The path dependencies of crate $1, one per line.
deps_of() {
  [ -f "$root/$1/Cargo.toml" ] || return 0
  sed -n 's/.*path *= *"\.\.\/\([A-Za-z0-9_-]*\)".*/\1/p' "$root/$1/Cargo.toml"
}

all_crates="$(members | tr '\n' ' ')"

emit() {
  local crates="$1"
  local rust=false
  [ -n "$crates" ] && rust=true
  printf 'proto=%s\nrust=%s\ncrates=%s\nflutter=%s\nlint=%s\n' \
    "$proto" "$rust" "$crates" "$flutter" "$lint"
}

all() {
  proto=true flutter=true lint=true
  emit "${all_crates% }"
  exit 0
}

if [ -n "${CI_PATHS:-}" ]; then
  paths="$CI_PATHS"
else
  base="${CI_BASE:-}"
  if [ -z "$base" ] || [ "$base" = 0000000000000000000000000000000000000000 ] ||
    ! git rev-parse -q --verify "$base^{commit}" >/dev/null; then
    echo "ci-changes: no base commit; running every check" >&2
    all
  fi
  paths="$(git diff --name-only "$base...HEAD")"
fi

proto=false flutter=false lint=false
touched=" "
read_by=" "
mark() { case "$touched" in *" $1 "*) ;; *) touched="$touched$1 " ;; esac; }
mark_input() { case "$read_by" in *" $1 "*) ;; *) read_by="$read_by$1 " ;; esac; }

while IFS= read -r path; do
  [ -z "$path" ] && continue
  case "$path" in
    .github/workflows/ci.yml | .github/scripts/ci-changes.sh | Cargo.toml | Cargo.lock | \
      rust-toolchain* | .cargo/* | .config/* | pbgen/*) all ;;
  esac
  case "$path" in
    proto/* | buf.yaml | buf.lock) proto=true ;;
  esac
  case "$path" in
    app/pubspec.yaml) ;;
    app/*) flutter=true ;;
  esac
  case "$path" in
    openspec/*) lint=true ;;
  esac
  for crate in $all_crates; do
    case "$path" in "$crate"/*) mark "$crate" ;; esac
  done
  while read -r crate prefixes; do
    [ -z "$crate" ] && continue
    for prefix in $prefixes; do
      case "$path" in "$prefix"*) mark_input "$crate" ;; esac
    done
  done <<<"$INPUTS"
done <<<"$paths"

# Close over dependents: a crate is tested when anything it depends on is.
changed=true
while $changed; do
  changed=false
  for crate in $all_crates; do
    case "$touched" in *" $crate "*) continue ;; esac
    for dep in $(deps_of "$crate"); do
      case "$touched" in
        *" $dep "*) mark "$crate"; changed=true; break ;;
      esac
    done
  done
done

# An input changes what a crate's tests read, not its code: it tests that
# crate alone.
crates=""
for crate in $all_crates; do
  case "$touched$read_by" in *" $crate "*) crates="$crates$crate " ;; esac
done
crates="${crates% }"
# fmt and clippy cover the whole workspace, so any Rust change runs lint too.
[ -n "$crates" ] && lint=true

echo "ci-changes: proto=$proto crates=[$crates] flutter=$flutter lint=$lint" >&2
emit "$crates"
