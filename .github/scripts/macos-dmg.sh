#!/usr/bin/env bash
# Builds, signs, notarizes and staples the macOS .dmg in CI (github-release-
# distribution D2, D3). Imports the Developer ID certificate and the notary
# credentials from environment secrets into a TEMPORARY keychain / temp files,
# runs deploy/desktop/package-macos.sh, and removes them on exit.
#
#   macos-dmg.sh release
#
# Needs (environment `release` secrets, never printed):
#   MACOS_DEVELOPER_ID_P12_B64, MACOS_DEVELOPER_ID_P12_PASSWORD
# and notarization credentials, either
#   MACOS_NOTARY_KEY_P8_B64, MACOS_NOTARY_KEY_ID, MACOS_NOTARY_ISSUER_ID
# (App Store Connect API key), or
#   MACOS_NOTARY_APPLE_ID, MACOS_NOTARY_PASSWORD (app-specific password).
#
# The dry run needs none of this: run `package-macos.sh dry-run` directly.
set -euo pipefail

[ "${1:-}" = release ] || { echo "usage: macos-dmg.sh release" >&2; exit 2; }

need() {
  local name
  for name in "$@"; do
    [ -n "${!name:-}" ] || { echo "macos-dmg.sh: $name is not set (environment release)" >&2; exit 1; }
  done
}
need MACOS_DEVELOPER_ID_P12_B64 MACOS_DEVELOPER_ID_P12_PASSWORD
if [ -n "${MACOS_NOTARY_KEY_P8_B64:-}" ]; then
  need MACOS_NOTARY_KEY_ID MACOS_NOTARY_ISSUER_ID
elif [ -n "${MACOS_NOTARY_APPLE_ID:-}" ]; then
  need MACOS_NOTARY_PASSWORD
else
  echo "macos-dmg.sh: no notary credentials (MACOS_NOTARY_KEY_P8_B64+KEY_ID+ISSUER_ID, or MACOS_NOTARY_APPLE_ID+PASSWORD)" >&2
  exit 1
fi

repo="$(git rev-parse --show-toplevel)"

umask 077
work="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/macos-signing.XXXXXX")"
keychain="$work/signing.keychain-db"
previous="$(security list-keychains -d user | tr -d '"' | sed 's/^[[:space:]]*//')"
cleanup() {
  # shellcheck disable=SC2086 # one keychain path per line, none with spaces on a runner
  [ -z "$previous" ] || security list-keychains -d user -s $previous >/dev/null 2>&1 || true
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

kc_password="$(openssl rand -hex 24)"
security create-keychain -p "$kc_password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$kc_password" "$keychain"
printf '%s' "$MACOS_DEVELOPER_ID_P12_B64" | base64 -d >"$work/developer-id.p12"
security import "$work/developer-id.p12" -k "$keychain" -P "$MACOS_DEVELOPER_ID_P12_PASSWORD" \
  -T /usr/bin/codesign -T /usr/bin/security >/dev/null
security set-key-partition-list -S apple-tool:,apple: -s -k "$kc_password" "$keychain" >/dev/null
# shellcheck disable=SC2086
security list-keychains -d user -s "$keychain" $previous

# Pick the identity by its SHA-1, so a second certificate can never be chosen.
identity_line="$(security find-identity -v -p codesigning "$keychain" | grep 'Developer ID Application' | head -1 || true)"
[ -n "$identity_line" ] || { echo "macos-dmg.sh: no valid 'Developer ID Application' identity in the imported .p12" >&2; exit 1; }
case "$identity_line" in
  *"(XMVHK3YASX)"*) ;;
  *) echo "macos-dmg.sh: the Developer ID identity is not for team XMVHK3YASX" >&2; exit 1 ;;
esac
SIGN_IDENTITY="$(printf '%s' "$identity_line" | awk '{print $2}')"
export SIGN_IDENTITY KEYCHAIN="$keychain"

if [ -n "${MACOS_NOTARY_KEY_P8_B64:-}" ]; then
  printf '%s' "$MACOS_NOTARY_KEY_P8_B64" | base64 -d >"$work/notary.p8"
  export NOTARY_KEY_PATH="$work/notary.p8" NOTARY_KEY_ID="$MACOS_NOTARY_KEY_ID" NOTARY_ISSUER_ID="$MACOS_NOTARY_ISSUER_ID"
else
  export NOTARY_APPLE_ID="$MACOS_NOTARY_APPLE_ID" NOTARY_PASSWORD="$MACOS_NOTARY_PASSWORD"
fi

export FLUTTER_XCODE_ARCHS=arm64
"$repo/deploy/desktop/package-macos.sh" release
