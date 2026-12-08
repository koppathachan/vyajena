#!/usr/bin/env bash
# Builds and checks the sideloadable Android APK in CI (github-release-
# distribution D4). A universal `flutter build apk --release`, signed with the
# DEDICATED DISTRIBUTION key — never the Play upload key (Play re-signs, so an
# upload-key APK would diverge from the Play build's signature).
#
#   android-apk.sh dry-run    throwaway key made here, no Firebase file,
#                             checked against the throwaway key's fingerprint
#   android-apk.sh release    the distribution key and Firebase file from the
#                             `release` environment, checked against the
#                             "Distribution key SHA-256" in app/store/signing.md
#
# release needs (environment secrets, never printed):
#   ANDROID_DISTRIBUTION_KEYSTORE_B64, ANDROID_DISTRIBUTION_STORE_PASSWORD,
#   ANDROID_DISTRIBUTION_KEY_PASSWORD, ANDROID_GOOGLE_SERVICES_JSON_B64.
# The key's alias is the fixed, public name "distribution".
#
# Key files live only in $RUNNER_TEMP (mode 0600) and are deleted on exit.
# Gradle reads them through -Pvyajena.keyProperties / -Pvyajena.googleServices
# (app/android/app/build.gradle.kts); nothing in app/ changes.
set -euo pipefail

mode="${1:-}"
case "$mode" in dry-run | release) ;; *) echo "usage: android-apk.sh dry-run|release" >&2; exit 2 ;; esac

repo="$(git rev-parse --show-toplevel)"
app="$repo/app"
apk="$app/build/app/outputs/flutter-apk/app-release.apk"
alias_name="distribution"

umask 077
keys="$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/android-apk-keys.XXXXXX")"
trap 'rm -rf "$keys"' EXIT

gradle_args=(-P "vyajena.keyProperties=$keys/key.properties")
printf 'storeFile=distribution.jks\nkeyAlias=%s\n' "$alias_name" >"$keys/key.properties"

if [ "$mode" = dry-run ]; then
  pw="$(openssl rand -hex 24)"
  keytool -genkeypair -noprompt -keystore "$keys/distribution.jks" -storetype PKCS12 \
    -alias "$alias_name" -keyalg RSA -keysize 2048 -validity 2 \
    -dname "CN=vyajena ci dry run (throwaway)" -storepass "$pw" -keypass "$pw" >/dev/null 2>&1
  VYAJENA_UPLOAD_STORE_PASSWORD="$pw"
  VYAJENA_UPLOAD_KEY_PASSWORD="$pw"
  expected="$(keytool -list -v -keystore "$keys/distribution.jks" -storepass "$pw" -alias "$alias_name" |
    sed -n 's/^[[:space:]]*SHA256:[[:space:]]*//p' | head -1)"
  # No Firebase file: the APK builds without push (push D8).
  gradle_args+=(-P "vyajena.googleServices=$keys/none.json" -P vyajena.allowNoPush=true)
else
  for name in ANDROID_DISTRIBUTION_KEYSTORE_B64 ANDROID_DISTRIBUTION_STORE_PASSWORD \
    ANDROID_DISTRIBUTION_KEY_PASSWORD ANDROID_GOOGLE_SERVICES_JSON_B64; do
    [ -n "${!name:-}" ] || { echo "android-apk.sh: $name is not set (environment release)" >&2; exit 1; }
  done
  expected="$(sed -n 's/^Distribution key SHA-256:[[:space:]]*//p' "$app/store/signing.md" | head -1 | tr -d '[:space:]')"
  [[ "$expected" =~ ^([0-9A-Fa-f]{2}:){31}[0-9A-Fa-f]{2}$ ]] ||
    { echo "android-apk.sh: app/store/signing.md has no 'Distribution key SHA-256: <fingerprint>' (owner task 1.5)" >&2; exit 1; }
  printf '%s' "$ANDROID_DISTRIBUTION_KEYSTORE_B64" | base64 -d >"$keys/distribution.jks"
  printf '%s' "$ANDROID_GOOGLE_SERVICES_JSON_B64" | base64 -d >"$keys/google-services.json"
  VYAJENA_UPLOAD_STORE_PASSWORD="$ANDROID_DISTRIBUTION_STORE_PASSWORD"
  VYAJENA_UPLOAD_KEY_PASSWORD="$ANDROID_DISTRIBUTION_KEY_PASSWORD"
  gradle_args+=(-P "vyajena.googleServices=$keys/google-services.json")
fi
export VYAJENA_UPLOAD_STORE_PASSWORD VYAJENA_UPLOAD_KEY_PASSWORD

cd "$app"
rm -f "$apk"
flutter build apk --release "${gradle_args[@]}"
unset VYAJENA_UPLOAD_STORE_PASSWORD VYAJENA_UPLOAD_KEY_PASSWORD

[ -f "$apk" ] || { echo "android-apk.sh: no APK at $apk" >&2; exit 1; }

# Signed by the distribution key, and only that key.
apksigner="$(find "${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Library/Android/sdk}}/build-tools" -name apksigner 2>/dev/null | sort -V | tail -1)"
[ -n "$apksigner" ] || { echo "android-apk.sh: apksigner not found (ANDROID_HOME/build-tools)" >&2; exit 1; }
certs="$("$apksigner" verify --print-certs "$apk")"
signer="$(printf '%s\n' "$certs" | sed -n 's/^Signer #1 certificate SHA-256 digest:[[:space:]]*//p' | head -1 | tr -d ':[:space:]' | tr 'A-F' 'a-f')"
want="$(printf '%s' "$expected" | tr -d ':[:space:]' | tr 'A-F' 'a-f')"
[ -n "$signer" ] && [ "$signer" = "$want" ] ||
  { echo "android-apk.sh: APK signer ${signer:-none} is not the distribution key $want" >&2; exit 1; }
[ "$(printf '%s\n' "$certs" | grep -c '^Signer #')" -eq 1 ] ||
  { echo "android-apk.sh: APK has more than one signer" >&2; exit 1; }

# A universal APK: the Rust core for every ABI Play serves.
entries="$(unzip -Z1 "$apk")"
for abi in arm64-v8a armeabi-v7a x86_64; do
  printf '%s\n' "$entries" | grep -qx "lib/$abi/libbridge.so" ||
    { echo "android-apk.sh: lib/$abi/libbridge.so missing from the APK" >&2; exit 1; }
done

echo "apk: $apk (signer SHA-256 $signer)"
