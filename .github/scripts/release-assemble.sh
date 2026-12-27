#!/usr/bin/env bash
# Assembles the GitHub Release assets for an app tag (github-release-
# distribution D1, D5).
#
#   release-assemble.sh <app-v tag> <artifacts dir> <out dir>
#
# <artifacts dir> holds one folder per downloaded workflow artifact:
#   dist-macos-dmg/*.dmg   dist-android-apk/*.apk
# or, when only one was built, its file itself: download-artifact unpacks a
# single match without a folder.
# A missing platform artifact is reported (a ::warning:: and a line in
# <out dir>/MISSING) and skipped, not an error; no assets at all is. The assets
# are renamed to <name>-<version>-<build>-<platform> (no '+', which GitHub would
# rewrite), and SHA256SUMS is computed over exactly the files left in <out dir>.
# An .ipa is never an asset: iOS is store-only.
set -euo pipefail

die() { echo "release-assemble: $*" >&2; exit 1; }

tag="${1:-}" in_dir="${2:-}" out="${3:-}"
[ -n "$tag" ] && [ -n "$in_dir" ] && [ -n "$out" ] || die "usage: release-assemble.sh <tag> <artifacts dir> <out dir>"
[ -d "$in_dir" ] || die "no artifacts directory '$in_dir' — no platform artifact was produced for $tag"
[[ "$tag" =~ ^app-v([0-9]+\.[0-9]+\.[0-9]+)\+([0-9]+)$ ]] || die "$tag is not app-v<name>+<build>"
stem="vyajena-${BASH_REMATCH[1]}-${BASH_REMATCH[2]}"

mkdir -p "$out"
: >"$out/MISSING"

# take <artifact folder> <extension> <suffix>
take() {
  local folder="$1" ext="$2" suffix="$3" found=() f
  while IFS= read -r f; do found+=("$f"); done < <(find "$in_dir/$folder" "$in_dir" -maxdepth 1 -type f -name "*.$ext" 2>/dev/null | sort)
  if [ "${#found[@]}" -eq 0 ]; then
    echo "::warning::no .$ext was built for $tag ($suffix); the release goes without it"
    echo "$suffix" >>"$out/MISSING"
  elif [ "${#found[@]}" -gt 1 ]; then
    die "more than one .$ext for $folder: ${found[*]}"
  else
    cp "${found[0]}" "$out/$stem-$suffix.$ext"
  fi
}

take dist-macos-dmg dmg macos-arm64
take dist-android-apk apk android

if [ ! -s "$out/MISSING" ]; then rm -f "$out/MISSING"; fi

shopt -s nullglob
assets=("$out"/*.dmg "$out"/*.apk)
[ "${#assets[@]}" -gt 0 ] || die "no .dmg or .apk to release for $tag"

sum() { if command -v sha256sum >/dev/null 2>&1; then sha256sum "$@"; else shasum -a 256 "$@"; fi; }
(cd "$out" && sum "${assets[@]##*/}" >SHA256SUMS && cat SHA256SUMS)

# Only the assets, their checksums and (not uploaded) the MISSING note.
for f in "$out"/*; do
  case "${f##*/}" in
    *.dmg | *.apk | SHA256SUMS | MISSING) ;;
    *) die "unexpected file in the release folder: ${f##*/}" ;;
  esac
done
