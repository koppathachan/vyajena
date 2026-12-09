#!/usr/bin/env bash
# Prints the distinct SHA-256 digests (lowercase hex) of the certificates that
# sign an APK, one per line, from `apksigner verify --print-certs` on stdin.
# Used by android-apk.sh (github-release-distribution: the APK is signed by the
# distribution key, and only that key).
#
#   apksigner verify --print-certs app.apk | .github/scripts/apk-signers.sh
#
# apksigner's output changed: build-tools 35 and older print
# "Signer #1 certificate SHA-256 digest: …"; 36.1 and newer print one line per
# signature scheme, "V2 Signer: certificate SHA-256 digest: …". Both are read.
# A source stamp (Play's, never on a locally built APK) is not a signer.
set -euo pipefail

grep -E '^(Signer #[0-9]+|V[0-9.]+ Signer( #[0-9]+)?:) certificate SHA-256 digest:' |
  sed -E 's/.*certificate SHA-256 digest://; s/[:[:space:]]//g' |
  tr 'A-F' 'a-f' | awk 'NF' | sort -u || true
