#!/usr/bin/env bash
# Packages the macOS app as a signed, notarized .dmg (desktop-macos D5:
# Signed, notarized distribution). Direct distribution, NOT the Mac App Store,
# so the app is Developer ID signed with the hardened runtime and NO App
# Sandbox — that keeps the login-Keychain permission dialog stable across
# rebuilds (see app/macos/Runner/Release.entitlements).
#
#   deploy/desktop/package-macos.sh            release: sign, notarize, staple
#                                              -> app/build/macos/<App>-<version>.dmg
#   deploy/desktop/package-macos.sh dry-run    build + ad-hoc sign + .dmg only: no
#                                              identity, no notarization, nothing
#                                              leaves the machine
#
# The build is arm64-only (github-release-distribution D3): the universal
# default trips Flutter 3.44.4's `lipo -verify_arch arm64 x86_64` on Xcode
# 27.2. Set FLUTTER_XCODE_ARCHS to override.
#
# Signing identity: SIGN_IDENTITY (default "Developer ID Application"); when
# KEYCHAIN is set, codesign looks only there (CI's temporary keychain).
#
# Notarization credentials, first match wins:
#   1. App Store Connect API key: NOTARY_KEY_PATH (.p8 file), NOTARY_KEY_ID,
#      NOTARY_ISSUER_ID
#   2. Apple ID: NOTARY_APPLE_ID + NOTARY_PASSWORD (app-specific password)
#   3. A stored keychain profile: NOTARY_PROFILE (default vyajena-notary)
#
# Owner-owed, one-time local setup (needs the Apple Developer account for team
# XMVHK3YASX): a "Developer ID Application" certificate in the login keychain
# and, for option 3,
#   xcrun notarytool store-credentials vyajena-notary \
#     --apple-id <apple-id> --team-id XMVHK3YASX --password <app-specific-pw>
# CI imports the certificate and credentials from GitHub Actions secrets.
set -euo pipefail

readonly TEAM_ID="XMVHK3YASX"

# Signs everything nested in <app> with Developer ID + hardened runtime + a
# secure timestamp, deepest first, then the app itself with its entitlements.
# A .framework is a directory (not a file), so it is matched with -type d;
# every bundle inside one is signed before the framework that holds it.
sign_app() {
  local app="$1" identity="$2" entitlements="$3" keychain="${4:-}"
  local -a args=(--force --timestamp --options runtime --sign "$identity")
  [[ -z "$keychain" ]] || args+=(--keychain "$keychain")

  local path depth stripped
  local -a nested=()
  while IFS= read -r path; do
    nested+=("$path")
  done < <(
    /usr/bin/find "$app/Contents" \
      \( -type d \( -name '*.framework' -o -name '*.xpc' -o -name '*.app' \) \
         -o -type f -name '*.dylib' \) -print0 2>/dev/null \
      | while IFS= read -r -d '' path; do
          stripped="${path//[!\/]/}"
          depth="${#stripped}"
          printf '%s\t%s\n' "$depth" "$path"
        done \
      | /usr/bin/sort -rn | /usr/bin/cut -f2-
  )

  for path in ${nested[@]+"${nested[@]}"}; do
    echo "    sign $path"
    codesign "${args[@]}" "$path"
  done
  codesign "${args[@]}" --entitlements "$entitlements" "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
}

# Submits <dmg> and waits. notarytool can exit 0 on a rejected submission, so
# the verdict is read from its JSON and anything but Accepted fails loudly
# with Apple's log.
notarize() {
  local dmg="$1"
  local -a auth
  if [[ -n "${NOTARY_KEY_PATH:-}" ]]; then
    auth=(--key "$NOTARY_KEY_PATH" --key-id "${NOTARY_KEY_ID:?NOTARY_KEY_ID}" --issuer "${NOTARY_ISSUER_ID:?NOTARY_ISSUER_ID}")
  elif [[ -n "${NOTARY_APPLE_ID:-}" ]]; then
    auth=(--apple-id "$NOTARY_APPLE_ID" --team-id "$TEAM_ID" --password "${NOTARY_PASSWORD:?NOTARY_PASSWORD}")
  else
    auth=(--keychain-profile "${NOTARY_PROFILE:-vyajena-notary}")
  fi

  local result status id
  result="$(xcrun notarytool submit "$dmg" "${auth[@]}" --wait --output-format json)" || {
    echo "$result" >&2
    echo "error: notarytool submit failed" >&2
    return 1
  }
  status="$(printf '%s' "$result" | /usr/bin/plutil -extract status raw -o - - 2>/dev/null || true)"
  id="$(printf '%s' "$result" | /usr/bin/plutil -extract id raw -o - - 2>/dev/null || true)"
  echo "    notarization $id: ${status:-unknown}"
  if [[ "$status" != "Accepted" ]]; then
    [[ -z "$id" ]] || xcrun notarytool log "$id" "${auth[@]}" >&2 || true
    echo "error: notarization was not accepted (status: ${status:-unknown})" >&2
    return 1
  fi
}

main() {
  local mode="${1:-release}"
  case "$mode" in release | dry-run) ;; *) echo "usage: package-macos.sh [release|dry-run]" >&2; exit 2 ;; esac

  local repo app_dir entitlements identity
  repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
  app_dir="$repo/app"
  entitlements="$app_dir/macos/Runner/Release.entitlements"
  identity="${SIGN_IDENTITY:-Developer ID Application}"
  [[ "$mode" = release ]] || identity="-"

  export FLUTTER_XCODE_ARCHS="${FLUTTER_XCODE_ARCHS:-arm64}"

  cd "$app_dir"

  echo "==> flutter build macos --release (archs: $FLUTTER_XCODE_ARCHS)"
  flutter build macos --release

  local app_bundle app_name version out_dir dmg
  app_bundle="$(/usr/bin/find build/macos/Build/Products/Release -maxdepth 1 -name '*.app' | head -n1)"
  if [[ -z "$app_bundle" ]]; then
    echo "error: no .app produced under build/macos/Build/Products/Release" >&2
    exit 1
  fi
  app_name="$(basename "$app_bundle" .app)"
  version="$(/usr/bin/sed -n 's/^version: //p' pubspec.yaml | /usr/bin/tr -d '[:space:]')"
  out_dir="build/macos"
  dmg="$out_dir/${app_name}-${version}.dmg"

  echo "==> codesign (${identity}, hardened runtime, no sandbox): $app_bundle"
  sign_app "$app_bundle" "$identity" "$entitlements" "${KEYCHAIN:-}"

  echo "==> build .dmg: $dmg"
  mkdir -p "$out_dir"
  rm -f "$dmg"
  /usr/bin/hdiutil create -volname "$app_name" -srcfolder "$app_bundle" \
    -ov -format UDZO "$dmg"

  if [[ "$mode" = dry-run ]]; then
    echo "==> dry run: ad-hoc signed, not notarized: $dmg"
    return 0
  fi

  local -a dmg_keychain=()
  [[ -z "${KEYCHAIN:-}" ]] || dmg_keychain=(--keychain "$KEYCHAIN")
  codesign --force --timestamp --sign "$identity" ${dmg_keychain[@]+"${dmg_keychain[@]}"} "$dmg"

  echo "==> notarize (team $TEAM_ID) and staple"
  notarize "$dmg"
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"

  echo "==> done: $dmg"
}

if [[ "${BASH_SOURCE[0]}" == "$0" ]]; then
  main "$@"
fi
