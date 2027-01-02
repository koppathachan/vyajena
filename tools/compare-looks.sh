#!/usr/bin/env bash
# theme-packs: The four themes look the same as before. Takes pictures of the
# main screens in every theme, or compares two sets taken on this machine.
#
#   tools/compare-looks.sh take <folder>
#   tools/compare-looks.sh compare <folder> <folder>
set -euo pipefail

usage() {
  echo "usage: $0 take <folder> | compare <folder> <folder>" >&2
  exit 1
}

case "${1:-}" in
take)
  [[ $# -eq 2 ]] || usage
  mkdir -p "$2"
  out="$(cd "$2" && pwd)"
  cd "$(dirname "$0")/../app"
  flutter test test/look/pictures.dart --dart-define=OUT="$out"
  find "$out" -name '*.png' | wc -l
  ;;
compare)
  [[ $# -eq 3 ]] || usage
  diff -rq "$2" "$3" && echo "all pictures are equal"
  ;;
*) usage ;;
esac
