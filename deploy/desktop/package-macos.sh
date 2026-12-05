#!/usr/bin/env bash
# Packages the macOS app as a signed, notarized .dmg (desktop-macos D5:
# Signed, notarized distribution). Direct distribution, NOT the Mac App Store,
# so the app is Developer ID signed with the hardened runtime and NO App
# Sandbox — that keeps the login-Keychain permission dialog stable across
# rebuilds (see app/macos/Runner/Release.entitlements).
#
#   deploy/desktop/package-macos.sh        -> build/macos/vyajena-<version>.dmg
#
# Owner-owed, one-time setup (cannot be scripted from here — needs the Apple
# Developer account for team XMVHK3YASX):
#   1. Create a "Developer ID Application" certificate and install it in the
#      login keychain (Xcode > Settings > Accounts, or the Developer portal).
#   2. Store a notarytool credential profile once:
#        xcrun notarytool store-credentials vyajena-notary \
#          --apple-id <apple-id> --team-id XMVHK3YASX --password <app-specific-pw>
# Then run this script. Override the identity / profile with SIGN_IDENTITY and
# NOTARY_PROFILE if they differ.
set -euo pipefail

readonly TEAM_ID="XMVHK3YASX"
readonly SIGN_IDENTITY="${SIGN_IDENTITY:-Developer ID Application}"
readonly NOTARY_PROFILE="${NOTARY_PROFILE:-vyajena-notary}"

repo="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
app_dir="$repo/app"
entitlements="$app_dir/macos/Runner/Release.entitlements"

cd "$app_dir"

echo "==> flutter build macos --release"
flutter build macos --release

app_bundle="$(/usr/bin/find build/macos/Build/Products/Release -maxdepth 1 -name '*.app' | head -n1)"
if [[ -z "$app_bundle" ]]; then
  echo "error: no .app produced under build/macos/Build/Products/Release" >&2
  exit 1
fi
app_name="$(basename "$app_bundle" .app)"
version="$(/usr/bin/sed -n 's/^version: //p' pubspec.yaml | /usr/bin/tr -d '[:space:]')"
out_dir="build/macos"
dmg="$out_dir/${app_name}-${version}.dmg"

echo "==> codesign (Developer ID, hardened runtime, no sandbox): $app_bundle"
# --deep is deprecated for distribution; sign nested code first, then the app.
/usr/bin/find "$app_bundle/Contents/Frameworks" -type f \( -name '*.dylib' -o -name '*.framework' \) -print0 2>/dev/null \
  | while IFS= read -r -d '' nested; do
      codesign --force --timestamp --options runtime \
        --sign "$SIGN_IDENTITY" "$nested"
    done
codesign --force --timestamp --options runtime \
  --entitlements "$entitlements" \
  --sign "$SIGN_IDENTITY" "$app_bundle"
codesign --verify --strict --verbose=2 "$app_bundle"

echo "==> build .dmg: $dmg"
rm -f "$dmg"
/usr/bin/hdiutil create -volname "$app_name" -srcfolder "$app_bundle" \
  -ov -format UDZO "$dmg"
codesign --force --timestamp --sign "$SIGN_IDENTITY" "$dmg"

echo "==> notarize (team $TEAM_ID, profile $NOTARY_PROFILE) and staple"
xcrun notarytool submit "$dmg" --keychain-profile "$NOTARY_PROFILE" --wait
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"

echo "==> done: $dmg"
