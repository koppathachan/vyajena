#!/usr/bin/env bash
# Signs an unsigned iOS archive once, before its App Store export, and checks
# the exported IPA. Shared by the release job (ios-ipa.sh) and the local
# fallback (app/store/build-ipa.sh), so the two cannot drift apart.
#
#   ios-sign.sh sign <Runner.app> <team id> <identity> [<keychain>]
#   ios-sign.sh check <ipa> <team id>
#
# sign: an unsigned archive carries no entitlements and the export keeps only
# what the archived signature holds, so the app and both extensions are signed
# with theirs. The identity can be "-" (ad hoc): the dry run signs a copy so.
# check: the IPA has an Apple Distribution signature, and the app and its
# extensions still hold the entitlements they need.
set -euo pipefail

readonly APP_GROUP="group.com.purplechaamba.vyajena"
readonly KEYCHAIN_GROUP_SUFFIX="com.purplechaamba.vyajena.gamepush"
readonly EXTENSIONS="NotificationService ShareExtension"

usage() {
  echo "usage: ios-sign.sh sign <Runner.app> <team id> <identity> [<keychain>] | check <ipa> <team id>" >&2
  exit 2
}
die() { echo "ios-sign.sh: $1" >&2; exit 1; }

ios="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../app/ios" && pwd)"

# Without whitespace: codesign prints the plist as it was laid out when signed.
entitlements_of() { codesign -d --entitlements :- "$1" 2>/dev/null | tr -d '[:space:]'; }

require_extensions() {
  local name
  for name in $EXTENSIONS; do
    [ -d "$1/PlugIns/$name.appex" ] || die "no $name.appex in ${1##*/}"
  done
}

# check_entitlements <app> <team id> <development|production>
check_entitlements() {
  local bundle="$1" team="$2" aps="$3" group="$2.$KEYCHAIN_GROUP_SUFFIX" app_ent nse_ent share_ent
  require_extensions "$bundle"
  app_ent="$(entitlements_of "$bundle")"
  nse_ent="$(entitlements_of "$bundle/PlugIns/NotificationService.appex")"
  share_ent="$(entitlements_of "$bundle/PlugIns/ShareExtension.appex")"

  [[ "$app_ent" == *"<key>aps-environment</key><string>$aps</string>"* ]] ||
    die "the app has no aps-environment = $aps: push would not arrive"
  echo "push: aps-environment = $aps"

  # Without the App Group the notification extension cannot read the metadata
  # the app leaves for it (smarter-notifications) and the app cannot take what
  # was shared to it (ios-share-extension).
  [[ "$app_ent" == *"<string>$APP_GROUP</string>"* ]] || die "the app is missing the App Group $APP_GROUP"
  [[ "$nse_ent" == *"<string>$APP_GROUP</string>"* ]] || die "NotificationService.appex is missing the App Group $APP_GROUP"
  [[ "$share_ent" == *"<string>$APP_GROUP</string>"* ]] || die "ShareExtension.appex is missing the App Group $APP_GROUP"
  echo "app group: $APP_GROUP on the app and both extensions"

  # Without the keychain group the notification extension cannot read the game
  # push keys the app stores (referee-game-push D10).
  [[ "$app_ent" == *"<string>$group</string>"* ]] || die "the app is missing the keychain group $group"
  [[ "$nse_ent" == *"<string>$group</string>"* ]] || die "NotificationService.appex is missing the keychain group $group"
  echo "keychain group: $group on the app and the notification extension"

  # The share extension holds no key (ios-share-extension D1).
  [[ "$share_ent" != *"$KEYCHAIN_GROUP_SUFFIX"* ]] || die "ShareExtension.appex has the game push keychain group"
}

sign() {
  local bundle="$1" team="$2" identity="$3" keychain="${4:-}" name
  local args=(--force --sign "$identity")
  [ -z "$keychain" ] || args+=(--keychain "$keychain")
  require_extensions "$bundle"
  # Only Xcode's own signing expands $(AppIdentifierPrefix); codesign gets
  # copies with the team id filled in.
  for name in Runner $EXTENSIONS; do
    sed "s/\$(AppIdentifierPrefix)/$team./g" "$ios/$name/$name.entitlements" >"$tmp/$name.entitlements"
  done
  # Inside out: the extensions first, then the app that seals them.
  for name in $EXTENSIONS; do
    codesign "${args[@]}" --entitlements "$tmp/$name.entitlements" "$bundle/PlugIns/$name.appex"
  done
  codesign "${args[@]}" --entitlements "$tmp/Runner.entitlements" "$bundle"
  check_entitlements "$bundle" "$team" development
}

check() {
  local ipa="$1" team="$2" bundle signature
  unzip -q "$ipa" -d "$tmp/ipa"
  bundle="$(ls -d "$tmp"/ipa/Payload/*.app)"
  codesign --verify --deep --strict "$bundle"
  signature="$(codesign -dvv "$bundle" 2>&1)"
  grep -E '^Authority=Apple Distribution' <<<"$signature" || die "the app is not signed by Apple Distribution"
  grep -Fx "TeamIdentifier=$team" <<<"$signature" || die "the app is not signed by team $team"
  check_entitlements "$bundle" "$team" production
}

mode="${1:-}"
[ "$#" -eq 0 ] || shift
case "$mode" in
  sign) [ "$#" -eq 3 ] || [ "$#" -eq 4 ] || usage ;;
  check) [ "$#" -eq 2 ] || usage ;;
  *) usage ;;
esac
[[ "$2" =~ ^[A-Z0-9]{10}$ ]] || die "'$2' is not a team id"
tmp="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/ios-sign.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT
"$mode" "$@"
