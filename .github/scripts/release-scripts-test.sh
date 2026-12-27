#!/usr/bin/env bash
# Tests for the release scripts and the workflow checker (ci-release tasks
# 2.x, 3.x). Local and in release-lint; needs git, ruby, bash. Builds nothing,
# reads no secret, talks to no service.
#
#   .github/scripts/release-scripts-test.sh
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
guard="$here/release-guard.sh"
check="$here/release-workflows-check.sh"

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
passed=0
failed=0

ok() { passed=$((passed + 1)); echo "ok    $1"; }
bad() { failed=$((failed + 1)); echo "FAIL  $1"; }

# expect_pass <name> <cmd...> / expect_fail <name> <needle> <cmd...>
expect_pass() {
  local name="$1"; shift
  if out="$("$@" 2>&1)"; then ok "$name"; else bad "$name"; printf "%s\n" "$out" | sed 's/^/      /'; fi
}
expect_fail() {
  local name="$1" needle="$2"; shift 2
  if out="$("$@" 2>&1)"; then
    bad "$name (passed, expected a failure)"
  elif [[ "$out" == *"$needle"* ]]; then
    ok "$name"
  else
    bad "$name (failed without '$needle')"; printf "%s\n" "$out" | sed 's/^/      /'
  fi
}

pin="3d3c42e5aac5ba805825da76410c181273ba90b1"

# A minimal good release workflow, to break one rule at a time.
good_workflow() {
  cat <<YML
name: release-x
on:
  push:
    tags: ["app-v*"]
  workflow_dispatch:
permissions: {}
jobs:
  dry:
    if: github.event_name == 'workflow_dispatch'
    runs-on: ubuntu-latest
    permissions:
      contents: read
    steps:
      - uses: actions/checkout@$pin # v7.0.1
        with:
          persist-credentials: false
      - run: echo dry
  real:
    if: github.event_name == 'push' && startsWith(github.ref, 'refs/tags/app-v')
    runs-on: ubuntu-latest
    environment: release
    permissions:
      contents: write
    steps:
      - run: .github/scripts/release-guard.sh environment release
      - run: echo "\${{ secrets.SOME_KEY }}"
YML
}

fixture() { # fixture <name> <file content on stdin> -> dir
  local d="$tmp/wf-$1"
  mkdir -p "$d"
  cat >"$d/${2:-release-x.yml}"
  echo "$d"
}

# --- release-automation/release-triggers --------------------------------------
# spec: release-automation/release-triggers
expect_pass "real workflows pass the checker" "$check" "$repo/.github/workflows"
d="$(good_workflow | fixture good)"
expect_pass "good fixture passes" "$check" "$d"
# spec: release-automation/release-triggers
d="$(printf 'on: pull_request_target\npermissions: {}\njobs: {}\n' | fixture prt other.yml)"
expect_fail "pull_request_target is refused" "other.yml: uses pull_request_target" "$check" "$d"
# spec: release-automation/release-triggers
d="$(good_workflow | sed 's/  workflow_dispatch:/  workflow_dispatch:\n  pull_request:/' | fixture pr)"
expect_fail "release workflow with pull_request is refused" "triggers other than" "$check" "$d"
d="$(good_workflow | sed 's/    tags: \["app-v\*"\]/    branches: [main]/' | fixture branch)"
expect_fail "release workflow on a branch push is refused" "push trigger must have tags only" "$check" "$d"

# --- release-automation/owner-approval-gate -----------------------------------
# spec: release-automation/owner-approval-gate
d="$(good_workflow | sed '/environment: release/d' | fixture noenv)"
expect_fail "job with secrets outside the environment" "job real uses secrets SOME_KEY without environment release" "$check" "$d"
# spec: release-automation/owner-approval-gate
d="$(good_workflow | sed "s/    if: github.event_name == 'push'.*/    if: always()/" | fixture anyref)"
expect_fail "environment job must run only on a tag push" "job real (environment release) must run only on a tag push" "$check" "$d"
# spec: release-automation/owner-approval-gate
d="$(good_workflow | awk '!d && /      contents: read/ { sub(/read/, "write"); d = 1 } 1' | fixture drywrite)"
expect_fail "write permission outside the environment" "job dry asks for contents: write" "$check" "$d"

# --- release-automation/release-secrets-only-in-the-release-environment -------
# spec: release-automation/release-secrets-only-in-the-release-environment
d="$(good_workflow | sed 's/      - run: echo dry/      - run: echo "${{ secrets.X }}"/' | fixture drysecret)"
expect_fail "dry-run job cannot read a secret" "job dry uses secrets X" "$check" "$d"
# spec: release-automation/release-secrets-only-in-the-release-environment
mkdir -p "$tmp/runner"
expect_fail "android release refuses to run without its secrets" "ANDROID_UPLOAD_KEYSTORE_B64 is not set" \
  env -i PATH="$PATH" HOME="$HOME" RUNNER_TEMP="$tmp/runner" bash -c "cd '$repo' && '$here/android-aab.sh' release"
if [ -z "$(ls -A "$tmp/runner")" ]; then ok "android key folder is deleted on exit"; else bad "android key folder left in RUNNER_TEMP"; fi
# spec: release-automation/ios-release-to-testflight
expect_fail "ios release refuses to run without its secrets" "IOS_DIST_CERT_P12_B64 is not set" \
  env -i PATH="$PATH" HOME="$HOME" RUNNER_TEMP="$tmp/runner" bash -c "cd '$repo' && '$here/ios-ipa.sh' release"
d="$(good_workflow | sed 's/          persist-credentials: false/          fetch-depth: 0/' | fixture persist)"
expect_fail "checkout must not keep the token" "checkout lacks persist-credentials: false" "$check" "$d"
d="$(good_workflow | sed "s|      - run: echo dry|      - uses: actions/cache@$pin # v4.0.0|" | fixture cache)"
expect_fail "release jobs use no cache" "uses a cache" "$check" "$d"

# --- release-automation/actions-pinned-to-commit-shas -------------------------
# spec: release-automation/actions-pinned-to-commit-shas
printf '    steps:\n      - uses: actions/checkout@v7\n' >"$tmp/unpinned.yml"
expect_fail "unpinned action" "unpinned.yml:2: actions/checkout@v7" "$guard" pins "$tmp/unpinned.yml"
printf '      - uses: actions/checkout@%s # v7.0.1\n      - uses: ./.github/actions/local\n' "$pin" >"$tmp/pinned.yml"
expect_pass "pinned action (and a local action) pass" "$guard" pins "$tmp/pinned.yml"
printf '      - uses: actions/checkout@%s\n' "$pin" >"$tmp/nocomment.yml"
expect_fail "pinned action without a version comment" "nocomment.yml:1" "$guard" pins "$tmp/nocomment.yml"
printf '      - uses: "actions/checkout@%s" # v7.0.1\n' "${pin:0:12}" >"$tmp/short.yml"
expect_fail "short SHA is refused" "short.yml:1" "$guard" pins "$tmp/short.yml"
d="$(good_workflow | sed "s|actions/checkout@$pin # v7.0.1|actions/checkout@v7|" | fixture unpinned)"
expect_fail "checker runs the pin check" "actions/checkout@v7" "$check" "$d"
d="$(good_workflow | fixture ci-unpinned)"
printf 'jobs:\n  test:\n    steps:\n      - uses: Swatinem/rust-cache@v2\n' >"$d/ci.yml"
expect_fail "the pin check covers every workflow" "ci.yml:4: Swatinem/rust-cache@v2" "$check" "$d"

# --- release-automation/release-tag-matches-the-repository --------------------
# A throwaway repo. main: "one" (1.0.0+4, server 0.1.0, tag app-v1.0.0+4) then
# "two" (1.0.0+5, server 0.2.0). Branch low: "two" + pubspec 1.0.1+4. Branch
# feature: "two" + one commit not on main.
r="$tmp/repo"
mkdir -p "$r/app" "$r/server"
git -C "$r" init -q -b main
git -C "$r" config user.email t@example.invalid
git -C "$r" config user.name test
git -C "$r" config commit.gpgsign false
git -C "$r" config tag.gpgsign false
printf "name: app\nversion: 1.0.0+4\n" >"$r/app/pubspec.yaml"
printf "[package]\nname = \"server\"\nversion = \"0.1.0\"\n\n[dependencies]\nfoo = { version = \"9.9.9\" }\n" >"$r/server/Cargo.toml"
git -C "$r" add -A && git -C "$r" commit -qm one
git -C "$r" tag app-v1.0.0+4
printf "name: app\nversion: 1.0.0+5\n" >"$r/app/pubspec.yaml"
printf "[package]\nname = \"server\"\nversion = \"0.2.0\"\n" >"$r/server/Cargo.toml"
git -C "$r" commit -qam two
git -C "$r" checkout -q -b low
printf "name: app\nversion: 1.0.1+4\n" >"$r/app/pubspec.yaml"
git -C "$r" commit -qam low
git -C "$r" checkout -q -b feature main
echo x >"$r/x" && git -C "$r" add x && git -C "$r" commit -qm off-main
git -C "$r" checkout -q main

# guard_case <commit> <tag> [main ref]: only app-v1.0.0+4 and <tag> exist.
guard_case() {
  (
    cd "$r"
    for t in $(git tag -l); do [ "$t" = app-v1.0.0+4 ] || git tag -d "$t" >/dev/null; done
    git tag "$2" "$1"
    git checkout -q "$2"
    MAIN_REF="${3:-main}" "$guard" tag "$2"
  )
}

# spec: release-automation/release-tag-matches-the-repository
expect_pass "app tag matches pubspec, build above earlier" guard_case main app-v1.0.0+5
# spec: release-automation/release-tag-matches-the-repository
expect_fail "app tag does not match pubspec" "app-v1.0.0+6 does not match app/pubspec.yaml version 1.0.0+5" guard_case main app-v1.0.0+6
# spec: release-automation/release-tag-matches-the-repository
expect_fail "build number not raised" "build 4 is not above the last released build 4" guard_case low app-v1.0.1+4 low
# spec: release-automation/release-tag-matches-the-repository
expect_fail "tag off main" "is not on main" guard_case feature server-v0.2.0
expect_fail "app tag off main" "is not on main" guard_case feature app-v1.0.0+5
# spec: release-automation/release-tag-matches-the-repository
expect_pass "server tag matches Cargo.toml" guard_case main server-v0.2.0
expect_fail "server tag does not match Cargo.toml" "does not match server/Cargo.toml version 0.2.0" guard_case main server-v0.3.0
expect_fail "other tag names are refused" "neither app-v* nor server-v*" guard_case main v1
expect_fail "HEAD must be the tag's commit" "HEAD is not the commit of app-v1.0.0+4" \
  bash -c "cd '$r' && git checkout -q main && MAIN_REF=main '$guard' tag app-v1.0.0+4"
expect_pass "version app" bash -c "cd '$r' && git checkout -q main && test \"\$('$guard' version app)\" = 1.0.0+5"
expect_pass "version server" bash -c "cd '$r' && test \"\$('$guard' version server)\" = 0.2.0"

# --- release-automation/server-release-files ----------------------------------
# spec: release-automation/server-release-files
wf="$repo/.github/workflows/release-server.yml"
if grep -q 'tools/build-server.sh' "$wf" &&
  [ "$(grep -c '= "SHA256SUMS rathole refereed vyajena-notify vyajena-server "' "$wf")" = 2 ] &&
  grep -q 'actions/attest-build-provenance@' "$wf" &&
  [ "$(grep -cE '^ +dist/(vyajena-server|vyajena-notify|refereed|rathole)$' "$wf")" = 4 ]; then
  ok "server release: build.sh, five files checked twice, provenance for all four binaries"
else
  bad "server release: build.sh, file list or provenance missing"
fi

# --- release-automation/android-release-to-internal-testing -------------------
# spec: release-automation/android-release-to-internal-testing
up="$here/play-upload.sh"
if grep -qx 'readonly TRACK="internal"' "$up" && ! grep -Eq '(production|alpha|beta)' "$up" &&
  [ "$(grep -o 'tracks/[^"]*' "$up" | sort -u)" = "tracks/\$TRACK" ]; then
  ok "play upload reaches only the internal track"
else
  bad "play upload names a track other than internal"
fi
expect_fail "play upload needs a token" "PLAY_ACCESS_TOKEN is not set" \
  env -i PATH="$PATH" bash -c "cd '$repo' && touch '$tmp/a.aab' && '$up' '$tmp/a.aab'"
if grep -Fq "release-check.sh\" \"\${check_args[@]}\" --aab" "$here/android-aab.sh" && grep -qx 'check_args=(--android-only)' "$here/android-aab.sh"; then ok "android runs the release check"; else bad "android skips the release check"; fi
if grep -q 'release-check.sh" --ios-only' "$here/ios-ipa.sh"; then ok "ios runs the release check"; else bad "ios skips the release check"; fi

# --- release-check.sh: a build number equal to the last tag ---------------------
rc="$tmp/release-check"
mkdir -p "$rc/app/store"
cp "$repo/app/store/release-check.sh" "$rc/app/store/"
git -C "$tmp" init -q release-check
git -C "$rc" -c user.email=t@example.invalid -c user.name=test -c commit.gpgsign=false commit -q --allow-empty -m base
git -C "$rc" tag 'app-v1.0.0+5'
version_line() { # version_line <build> [<flag>]: the check's version line; the rest has nothing to check
  printf 'version: 1.0.0+%s\n' "$1" >"$rc/app/pubspec.yaml"
  shift
  { "$rc/app/store/release-check.sh" --ios-only "$@" 2>/dev/null || true; } | grep -E '^(PASS|FAIL)  version ' | cut -c1-4
}
# spec: app-release/one-version-source
if [ "$(version_line 5)" = FAIL ]; then ok "a tagged build number fails the release check"; else bad "a tagged build number passes the release check"; fi
if [ "$(version_line 5 --allow-tagged-build)" = PASS ]; then ok "a dry run accepts the tagged build number"; else bad "a dry run refuses the tagged build number"; fi
if [ "$(version_line 4 --allow-tagged-build)" = FAIL ]; then ok "a dry run refuses an older build number"; else bad "a dry run accepts an older build number"; fi

# --- ios-sign.sh, with a codesign that keeps each bundle's entitlements in a file
if grep -q 'ios_sign" check' "$here/ios-ipa.sh" && grep -q 'ios_sign" check' "$repo/app/store/build-ipa.sh"; then
  ok "release job and local build share the signing check"
else
  bad "release job or local build skips ios-sign.sh check"
fi
fake="$tmp/ios-sign"
mkdir -p "$fake/bin"
cat >"$fake/bin/codesign" <<'SH'
#!/usr/bin/env bash
bundle="${!#}"
case " $* " in
  *" --verify "*) ;;
  *" -dvv "*) printf 'Authority=%s\nTeamIdentifier=ABCDE12345\n' "${FAKE_AUTHORITY:-Apple Distribution: x}" >&2 ;;
  *" -d "*) cat "$bundle/signed" ;;
  *)
    while [ "$1" != --entitlements ]; do shift; done
    cp "$2" "$bundle/signed"
    echo "signed ${bundle##*/}"
    ;;
esac
SH
chmod +x "$fake/bin/codesign"
ios_sign() { PATH="$fake/bin:$PATH" "$here/ios-sign.sh" "$@"; }
new_app() {
  rm -rf "$fake/Payload"
  mkdir -p "$fake/Payload/Runner.app/PlugIns/NotificationService.appex" "$fake/Payload/Runner.app/PlugIns/ShareExtension.appex"
}
exported() { # exported [<sed script> <bundle>]: an IPA as the export leaves it, one bundle altered
  new_app
  ios_sign sign "$fake/Payload/Runner.app" ABCDE12345 - >/dev/null
  sed 's/>development</>production</' "$fake/Payload/Runner.app/signed" >"$fake/ent" && mv "$fake/ent" "$fake/Payload/Runner.app/signed"
  if [ "$#" = 2 ]; then
    sed "$1" "$fake/Payload/$2/signed" >"$fake/ent" && mv "$fake/ent" "$fake/Payload/$2/signed"
  fi
  rm -f "$fake/app.ipa"
  (cd "$fake" && zip -qr app.ipa Payload)
}
# spec: release-automation/ios-release-to-testflight
new_app
expect_pass "ios-sign signs the app and both extensions" ios_sign sign "$fake/Payload/Runner.app" ABCDE12345 -
if [ "$(grep '^signed' <<<"$out" | tr '\n' ' ')" = "signed NotificationService.appex signed ShareExtension.appex signed Runner.app " ]; then
  ok "ios-sign signs the extensions before the app"
else
  bad "ios-sign signing order (got: $out)"
fi
if grep -rq 'AppIdentifierPrefix' "$fake/Payload"; then bad "ios-sign leaves AppIdentifierPrefix"; else ok "ios-sign expands AppIdentifierPrefix"; fi
exported
expect_pass "ios-sign accepts a complete IPA" ios_sign check "$fake/app.ipa" ABCDE12345
expect_fail "ios-sign refuses a development signature" "not signed by Apple Distribution" \
  env FAKE_AUTHORITY="Apple Development: x" PATH="$fake/bin:$PATH" "$here/ios-sign.sh" check "$fake/app.ipa" ABCDE12345
expect_fail "ios-sign refuses another team" "not signed by team" ios_sign check "$fake/app.ipa" ZZZZZ99999
exported 's/>production</>development</' Runner.app
expect_fail "ios-sign refuses an IPA without production push" "no aps-environment = production" ios_sign check "$fake/app.ipa" ABCDE12345
for bundle in Runner.app Runner.app/PlugIns/NotificationService.appex Runner.app/PlugIns/ShareExtension.appex; do
  exported 's/>group\./>other./' "$bundle"
  expect_fail "ios-sign refuses ${bundle##*/} without the App Group" "missing the App Group" ios_sign check "$fake/app.ipa" ABCDE12345
done
for bundle in Runner.app Runner.app/PlugIns/NotificationService.appex; do
  exported 's/gamepush/other/' "$bundle"
  expect_fail "ios-sign refuses ${bundle##*/} without the keychain group" "missing the keychain group" ios_sign check "$fake/app.ipa" ABCDE12345
done
exported 's/>group\.\(.*\)</>group.\1<\/string><string>ABCDE12345.com.purplechaamba.vyajena.gamepush</' Runner.app/PlugIns/ShareExtension.appex
expect_fail "ios-sign refuses a share extension that can read keys" "has the game push keychain group" ios_sign check "$fake/app.ipa" ABCDE12345
new_app
rmdir "$fake/Payload/Runner.app/PlugIns/NotificationService.appex"
expect_fail "ios-sign refuses an archive without the notification extension" "no NotificationService.appex" \
  ios_sign sign "$fake/Payload/Runner.app" ABCDE12345 -

# --- release-automation/dry-run-builds-without-secrets ------------------------
# spec: release-automation/dry-run-builds-without-secrets
if ruby -ryaml -e '
  %w[release-app.yml release-server.yml].each do |f|
    d = YAML.safe_load(File.read(File.join(ARGV[0], f)))
    on = d["on"] || d[true]
    abort "#{f}: no workflow_dispatch" unless on.key?("workflow_dispatch")
  end
  d = YAML.safe_load(File.read(File.join(ARGV[0], "release-app.yml")))
  %w[android-dry-run ios-dry-run].each do |j|
    job = d["jobs"][j] or abort "no job #{j}"
    abort "#{j} has an environment" if job.key?("environment")
    abort "#{j} not dispatch-only" unless job["if"] == "github.event_name == '"'"'workflow_dispatch'"'"'"
  end' "$repo/.github/workflows"; then ok "dry-run jobs exist, dispatch-only, no environment"; else bad "dry-run jobs"; fi

# --- release-automation/server-deploys-stay-manual --------------------------------
# spec: release-automation/server-deploys-stay-manual
d="$(good_workflow | sed 's/      - run: echo dry/      - run: ssh server@host true/' | fixture ssh)"
expect_fail "workflow reaching the server is refused" "reaches the server or relay" "$check" "$d"

# --- release-automation/owner-approval-gate: the environment is really protected
# spec: release-automation/owner-approval-gate
d="$(good_workflow | sed "/release-guard.sh environment release/d" | fixture noenvcheck)"
expect_fail "release job must first check the environment" "job real must first run release-guard.sh environment release" "$check" "$d"
env_json() { # env_json <reviewer> <admin bypass> <custom policies>
  printf '{"name":"release","can_admins_bypass":%s,"protection_rules":[{"type":"required_reviewers","reviewers":[{"type":"User","reviewer":{"login":"%s"}}]},{"type":"branch_policy"}],"deployment_branch_policy":{"protected_branches":false,"custom_branch_policies":%s}}' "$2" "$1" "$3"
}
tags_json='{"total_count":2,"branch_policies":[{"name":"server-v*","type":"tag"},{"name":"app-v*","type":"tag"}]}'
env_json koppathachan false true >"$tmp/env-good.json"
printf "%s" "$tags_json" >"$tmp/pol-good.json"
# spec: release-automation/owner-approval-gate
expect_pass "protected environment passes" "$guard" environment-json release koppathachan "$tmp/env-good.json" "$tmp/pol-good.json"
printf '{"name":"release","can_admins_bypass":true,"protection_rules":[],"deployment_branch_policy":null}' >"$tmp/env-new.json"
printf '{"total_count":0,"branch_policies":[]}' >"$tmp/pol-none.json"
expect_fail "auto-created environment is refused" "no required reviewer koppathachan" "$guard" environment-json release koppathachan "$tmp/env-new.json" "$tmp/pol-none.json"
env_json mallory false true >"$tmp/env-other.json"
expect_fail "another reviewer is refused" "no required reviewer koppathachan" "$guard" environment-json release koppathachan "$tmp/env-other.json" "$tmp/pol-good.json"
env_json koppathachan true true >"$tmp/env-bypass.json"
expect_fail "admin bypass is refused" "administrators can bypass it" "$guard" environment-json release koppathachan "$tmp/env-bypass.json" "$tmp/pol-good.json"
printf '{"total_count":3,"branch_policies":[{"name":"server-v*","type":"tag"},{"name":"app-v*","type":"tag"},{"name":"main","type":"branch"}]}' >"$tmp/pol-branch.json"
expect_fail "a branch rule is refused" "not exactly tags app-v* and server-v*" "$guard" environment-json release koppathachan "$tmp/env-good.json" "$tmp/pol-branch.json"

# --- release-automation/release-secrets-only-in-the-release-environment: store keys away from build code
# spec: release-automation/release-secrets-only-in-the-release-environment
d="$(good_workflow | sed "s/      contents: write/      contents: read\n      id-token: write/; s|      - run: echo \"\${{ secrets.SOME_KEY }}\"|      - run: .github/scripts/android-aab.sh release|" | fixture oidc)"
expect_fail "build step with id-token must not reach the OIDC token" "can ask for the OIDC token" "$check" "$d"
d="$(good_workflow | sed "s/      contents: write/      contents: read\n      id-token: write/; s|      - run: echo \"\${{ secrets.SOME_KEY }}\"|      - run: env -u ACTIONS_ID_TOKEN_REQUEST_TOKEN -u ACTIONS_ID_TOKEN_REQUEST_URL .github/scripts/android-aab.sh release|" | fixture oidcok)"
expect_pass "build step without the OIDC token passes" "$check" "$d"
# spec: release-automation/ios-release-to-testflight
d="$(good_workflow | sed "s|      - run: echo \"\${{ secrets.SOME_KEY }}\"|      - run: .github/scripts/ios-ipa.sh release \${{ secrets.ASC_KEY_ID }}|" | fixture asc)"
expect_fail "App Store Connect key only in the upload step" "gets the App Store Connect key but does not only upload" "$check" "$d"
expect_fail "ios upload needs the API key" "ASC_KEY_ID is not set" \
  env -i PATH="$PATH" HOME="$HOME" bash -c "cd '$repo' && touch '$tmp/a.ipa' && '$here/ios-ipa.sh' upload '$tmp/a.ipa'"

# --- ci.yml: each check runs only when its code changed (design D16) ---------
# test-pyramid D1: Rust tests run per crate, closed over dependents, read from
# the members' Cargo.toml path dependencies.
c="$tmp/changes"
git -C "$tmp" init -q -b main changes
git -C "$c" config user.email t@example.invalid
git -C "$c" config user.name test
git -C "$c" config commit.gpgsign false
echo a >"$c/README.md"
printf '[workspace]\nmembers = ["bridge", "client", "protocol", "server"]\n' >"$c/Cargo.toml"
for crate in protocol server client bridge; do mkdir -p "$c/$crate"; done
printf '[package]\n' >"$c/protocol/Cargo.toml"
printf '[dependencies]\nprotocol = { path = "../protocol" }\n' >"$c/server/Cargo.toml"
printf '[dependencies]\nprotocol = { path = "../protocol" }\n[dev-dependencies]\nserver = { path = "../server" }\n' >"$c/client/Cargo.toml"
printf '[dependencies]\nclient = { path = "../client" }\n[dev-dependencies]\nserver = { path = "../server" }\n' >"$c/bridge/Cargo.toml"
git -C "$c" add -A && git -C "$c" commit -qm base
changes_for() { # changes_for <path> -> the detector's output for one changed file
  (
    cd "$c"
    git checkout -q main
    git checkout -q -B "try" main
    mkdir -p "$(dirname "$1")" && echo x >>"$1" && git add -A && git commit -qm change
    CI_BASE=main "$here/ci-changes.sh" 2>/dev/null | tr "\n" " "
  )
}
expect_out() { # expect_out <name> <path> <expected>
  local got
  got="$(changes_for "$2")"
  if [ "$got" = "$3" ]; then ok "$1"; else bad "$1 (got: $got)"; fi
}
none="proto=false rust=false crates= flutter=false lint=false "
all="proto=true rust=true crates=bridge client protocol server flutter=true lint=true "
expect_out "docs only: nothing runs" docs/x.md "$none"
expect_out "openspec change: just lint (validate)" openspec/changes/x/tasks.md "proto=false rust=false crates= flutter=false lint=true "
# spec: test-pyramid/ci-runs-the-tests-of-every-crate-a-change-can-break
expect_out "spec change: the server tests that read specs" openspec/specs/x/spec.md "proto=false rust=true crates=server flutter=false lint=true "
expect_out "release workflow only: nothing runs here" .github/workflows/release-app.yml "$none"
# spec: test-pyramid/ci-runs-the-tests-of-every-crate-a-change-can-break
expect_out "server code: server and the crates whose tests start it" server/src/main.rs "proto=false rust=true crates=bridge client server flutter=false lint=true "
# spec: test-pyramid/ci-runs-the-tests-of-every-crate-a-change-can-break
expect_out "client code: client and bridge, not server" client/src/engine/mod.rs "proto=false rust=true crates=bridge client flutter=false lint=true "
# spec: test-pyramid/ci-runs-the-tests-of-every-crate-a-change-can-break
expect_out "protocol code: every crate" protocol/src/lib.rs "proto=false rust=true crates=bridge client protocol server flutter=false lint=true "
expect_out "Cargo.lock: everything" Cargo.lock "$all"
expect_out "proto: proto and the server tests that read it" proto/vyajena/v1/x.proto "proto=true rust=true crates=server flutter=false lint=true "
expect_out "app: flutter" app/lib/main.dart "proto=false rust=false crates= flutter=true lint=false "
expect_out "pubspec version bump: nothing runs" app/pubspec.yaml "$none"
expect_out "pubspec.lock (dependency change): flutter" app/pubspec.lock "proto=false rust=false crates= flutter=true lint=false "
expect_out "ci.yml: everything" .github/workflows/ci.yml "$all"
# spec: test-build-speed/ci-runs-the-tests-in-parallel-partitions
expect_out "nextest config: everything" .config/nextest.toml "$all"
got="$(cd "$c" && CI_BASE=0000000000000000000000000000000000000000 "$here/ci-changes.sh" 2>/dev/null | tr "\n" " ")"
if [ "$got" = "$all" ]; then ok "no base: everything"; else bad "no base: everything (got: $got)"; fi

# --- app-distribution: the GitHub Release's files ------------------------------
assembled() { # assembled <artifacts dir> -> the release folder's files, sums checked
  local out
  out="$(mktemp -d "$tmp/out.XXXXXX")"
  "$here/release-assemble.sh" app-v1.2.3+4 "$1" "$out" >/dev/null 2>&1 || { echo failed; return; }
  (cd "$out" && { sha256sum -c SHA256SUMS || shasum -a 256 -c SHA256SUMS; } >/dev/null 2>&1) || { echo "bad sums"; return; }
  (cd "$out" && for f in *; do printf '%s ' "$f"; done)
}
expect_assembled() {
  local got
  got="$(assembled "$2")"
  if [ "$got" = "$3" ]; then ok "$1"; else bad "$1 (got: '$got')"; fi
}
a="$tmp/art"
mkdir -p "$a/both/dist-macos-dmg" "$a/both/dist-android-apk" "$a/apk" "$a/dmg" "$a/folder/dist-android-apk" "$a/none" "$a/two"
touch "$a/both/dist-macos-dmg/x.dmg" "$a/both/dist-android-apk/app-release.apk" "$a/apk/app-release.apk" \
  "$a/dmg/x.dmg" "$a/folder/dist-android-apk/app-release.apk" "$a/two/1.apk" "$a/two/2.apk"
expect_assembled "both platforms: a folder each" "$a/both" "SHA256SUMS vyajena-1.2.3-4-android.apk vyajena-1.2.3-4-macos-arm64.dmg "
# spec: app-distribution/a-github-release-is-published-per-app-tag
expect_assembled "only the apk, unpacked without its folder" "$a/apk" "MISSING SHA256SUMS vyajena-1.2.3-4-android.apk "
expect_assembled "only the dmg, unpacked without its folder" "$a/dmg" "MISSING SHA256SUMS vyajena-1.2.3-4-macos-arm64.dmg "
expect_assembled "only the apk, in its folder" "$a/folder" "MISSING SHA256SUMS vyajena-1.2.3-4-android.apk "
expect_assembled "nothing built is refused" "$a/none" "failed"
expect_assembled "two apks are refused" "$a/two" "failed"

# --- app-distribution: the APK's signer, from either apksigner format -----------
signers() { printf '%b' "$1" | "$here/apk-signers.sh" | tr '\n' ' '; }
expect_signers() {
  local name="$1" input="$2" want="$3" got
  got="$(signers "$input")"
  if [ "$got" = "$want" ]; then ok "$name"; else bad "$name (got: '$got')"; fi
}
# spec: app-distribution/direct-download-artifacts-are-release-signed-and-installable
expect_signers "apksigner <= 35: Signer #1" \
  'Signer #1 certificate DN: CN=x\nSigner #1 certificate SHA-256 digest: E0F6EB30\nSigner #1 certificate SHA-1 digest: 66\n' "e0f6eb30 "
# spec: app-distribution/direct-download-artifacts-are-release-signed-and-installable
expect_signers "apksigner >= 36.1: one line per scheme, one key" \
  'V2 Signer: certificate DN: CN=x\nV2 Signer: certificate SHA-256 digest: e0f6eb30\nV3 Signer: certificate SHA-256 digest: e0:f6:eb:30\n' "e0f6eb30 "
# spec: app-distribution/direct-download-artifacts-are-release-signed-and-installable
expect_signers "two keys are two signers" \
  'Signer #1 certificate SHA-256 digest: aa\nSigner #2 certificate SHA-256 digest: bb\n' "aa bb "
# spec: app-distribution/direct-download-artifacts-are-release-signed-and-installable
expect_signers "a source stamp is not a signer" \
  'V2 Signer: certificate SHA-256 digest: aa\nSource Stamp Signer: certificate SHA-256 digest: bb\n' "aa "
# spec: app-distribution/direct-download-artifacts-are-release-signed-and-installable
expect_signers "unsigned: no signer" 'DOES NOT VERIFY\n' ""

echo
echo "$passed passed, $failed failed"
[ "$failed" = 0 ]
