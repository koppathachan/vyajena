#!/usr/bin/env bash
# Runs the app's integration test (flutter-app task 6.2, design D6/D7) on one
# iOS Simulator or Android emulator:
#
#   app/integration_test/run.sh <device id> [chat|images|closeddm|game|vyrds|vyrdsstuck|quiet|stranger]   # flutter devices lists them
#
# chat (the default) is chat_test.dart with bridge/tests/app_peer.rs; images is
# images_test.dart with bridge/tests/app_peer_images.rs (the server gets a picture
# store in its temp folder).
#
# closeddm is closed_dm_test.dart with bridge/tests/app_peer_closed_dm.rs
# (change `remove-closed-dm`): the script also checks the server log for the
# Dms.RemoveClosedDm call.
#
# game is game_test.dart with bridge/tests/app_peer_game.rs (change
# `la-pipopipette`): the server advertises a 2x3 board cap, which the app must
# read from GetServerInfo, and the app and the admin play one game to the end.
#
# vyrds is vyrds_test.dart with bridge/tests/app_peer_vyrds.rs (change
# `vyrds-games`): beside the chat server the script starts a game server, a
# federation link between the two and `refereed`, which judges the game with
# the ruleset and the word list of the Vyrds revision that Cargo.toml pins.
#
# vyrdsstuck is vyrds_stuck_test.dart with bridge/tests/app_peer_vyrds_stuck.rs
# (change `clear-stuck-games`) on the same servers: the script freezes the
# referee while a game starts and lets it go on once the app cancelled the game.
#
# quiet is quiet_test.dart with bridge/tests/app_peer_quiet.rs (change
# `quiet-devices-self-rejoin`): the server calls a device quiet after seconds, so
# the app is paused while it is away, comes back alone, and evicts a quiet phone.
#
# stranger is stranger_test.dart with bridge/tests/app_peer_stranger.rs (change
# `invite-proof`): the app joins with what a host can read of an invite, nobody
# lets it in, and the admin refuses it.
#
# 1. starts a temp server (cargo's debug/server) on a free port with its data in
#    a temp folder: never server/local.toml, so the owner's invite is safe;
# 2. starts the admin's device on the host (bridge/tests/app_peer.rs,
#    driven through the core), which registers from the server's bootstrap
#    invite, creates the group and an invite for bob;
# 3. on an Android emulator, `adb reverse` so the invite's 127.0.0.1:<port>
#    reaches the Mac (the iOS Simulator reaches it directly);
# 4. runs integration_test/chat_test.dart on the device as Bob;
# 5. stops the peer and the server and removes the temp folder.
#
# On Xcode 27.2 never `flutter build ios --simulator` (lipo fails, design
# D2); `flutter test integration_test -d <simulator>` builds one
# architecture and works.
set -euo pipefail

device="${1:?usage: $0 <device id> [chat|images|closeddm|game|vyrds|vyrdsstuck|quiet|stranger]}"
scenario="${2:-chat}"
case "$scenario" in
  chat) peer_test=app_peer app_test=chat_test.dart ;;
  images) peer_test=app_peer_images app_test=images_test.dart ;;
  closeddm) peer_test=app_peer_closed_dm app_test=closed_dm_test.dart ;;
  game) peer_test=app_peer_game app_test=game_test.dart ;;
  vyrds) peer_test=app_peer_vyrds app_test=vyrds_test.dart ;;
  vyrdsstuck) peer_test=app_peer_vyrds_stuck app_test=vyrds_stuck_test.dart ;;
  quiet) peer_test=app_peer_quiet app_test=quiet_test.dart ;;
  stranger) peer_test=app_peer_stranger app_test=stranger_test.dart ;;
  *) echo "usage: $0 <device id> [chat|images|closeddm|game|vyrds|vyrdsstuck|quiet|stranger]" >&2; exit 1 ;;
esac
app_dir="$(cd "$(dirname "$0")/.." && pwd)"
repo="$(cd "$app_dir/.." && pwd)"
work="$(mktemp -d "${TMPDIR:-/tmp}/vyajena-it.XXXXXX")"
server_pid=""
game_pid=""
referee_pid=""
referee_switch_pid=""
peer_pid=""
reversed=""
adb="$(command -v adb || echo "${ANDROID_HOME:-$HOME/Library/Android/sdk}/platform-tools/adb")"

cleanup() {
  [[ -n "$peer_pid" ]] && kill "$peer_pid" 2>/dev/null || true
  [[ -n "$referee_switch_pid" ]] && kill "$referee_switch_pid" 2>/dev/null || true
  [[ -n "$referee_pid" ]] && kill "$referee_pid" 2>/dev/null || true
  [[ -n "$referee_pid" ]] && kill -CONT "$referee_pid" 2>/dev/null || true
  [[ -n "$game_pid" ]] && kill "$game_pid" 2>/dev/null || true
  [[ -n "$server_pid" ]] && kill "$server_pid" 2>/dev/null || true
  wait 2>/dev/null || true
  [[ -n "$reversed" ]] && "$adb" -s "$device" reverse --remove "tcp:$reversed" 2>/dev/null || true
  rm -rf "$work"
}
trap cleanup EXIT

wait_for() { # <what> <seconds> <command...>
  local what="$1" seconds="$2"
  shift 2
  for _ in $(seq 1 $((seconds * 4))); do
    if "$@"; then return 0; fi
    sleep 0.25
  done
  echo "timed out waiting for $what" >&2
  return 1
}

free_port() {
  python3 -c 'import socket; s = socket.socket(); s.bind(("127.0.0.1", 0)); print(s.getsockname()[1])'
}

# The value of `key=` in a server's log.
logged() { # <log file> <key>
  tr ' ' '\n' < "$1" | sed -n "s/^$2=//p" | head -1
}

# A TLS pin as `[[federation_link]]` wants it: base64url without padding.
pin_b64() { # <64 hex characters>
  python3 -c 'import base64, sys; print(base64.urlsafe_b64encode(bytes.fromhex(sys.argv[1])).decode().rstrip("="))' "$1"
}

port="$(free_port)"
mkdir -p "$work/blobs"
cat > "$work/server.toml" <<EOF
server_id = "chat"
admin_username = "akira"
listen_address = "127.0.0.1:$port"
public_address = "127.0.0.1:$port"
database_path = "server.sqlite"
key_dir = "keys"

[blob_store]
backend = "filesystem"
path = "blobs"
EOF
if [[ $scenario == game ]]; then
  cat >> "$work/server.toml" <<EOF

[limits]
max_game_box_rows = 3
max_game_box_cols = 2
EOF
elif [[ $scenario == quiet ]]; then
  cat >> "$work/server.toml" <<EOF

[limits]
inactivity_timeout = 20
sweep_interval = 2
EOF
fi

echo "== building the server and the host peer"
(cd "$repo" && cargo build -q -p server)
# Cargo's target folder (CARGO_TARGET_DIR may move it out of the repo).
target_dir="$(cd "$repo" && cargo metadata -q --format-version 1 --no-deps |
  python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')"

if [[ $scenario == vyrds* ]]; then
  (cd "$repo" && cargo build -q -p refereed)
  # The ruleset and the word list of the pinned Vyrds revision, from cargo's
  # checkout of it.
  vyrds_data="$(cd "$repo" && cargo metadata -q --format-version 1 |
    python3 -c 'import json, pathlib, sys
for package in json.load(sys.stdin)["packages"]:
    if package["name"] == "vyrds-proto":
        print(pathlib.Path(package["manifest_path"]).parents[2] / "data")')"
  [[ -f "$vyrds_data/classic.json" ]] || { echo "no Vyrds data in $vyrds_data" >&2; exit 1; }
  word_list="$(find "$vyrds_data/words" -name '*.vwl' | sort | tail -1)"

  game_port="$(free_port)"
  mkdir -p "$work/game/blobs" "$work/referee"
  cat > "$work/referee/refereed.toml" <<EOF
data_dir = "$work/referee/core"
key_file = "$work/referee/referee.keys"
store_path = "$work/referee/referee.sqlite"
EOF
  referee_key="$("$target_dir/debug/refereed" identity --config "$work/referee/refereed.toml" |
    sed -n 's/^identity_public_key = //p')"
  cat > "$work/game/server.toml" <<EOF
server_id = "game"
admin_username = "keeper"
listen_address = "127.0.0.1:$game_port"
public_address = "127.0.0.1:$game_port"
database_path = "server.sqlite"
key_dir = "keys"

[blob_store]
backend = "filesystem"
path = "blobs"

[referee_account]
username = "referee"
identity_public_key = "$referee_key"
EOF

  # The game server's first start makes its TLS key; the chat server pins it.
  NO_COLOR=1 "$target_dir/debug/server" --config "$work/game/server.toml" > "$work/game-first.log" 2>&1 &
  game_pid=$!
  wait_for "the game server's TLS pin" 30 grep -q 'tls_spki_sha256=' "$work/game-first.log"
  game_pin="$(logged "$work/game-first.log" tls_spki_sha256)"
  kill "$game_pid"
  wait "$game_pid" 2>/dev/null || true
  game_pid=""
  cat >> "$work/server.toml" <<EOF

[[federation_link]]
peer_server_id = "game"
peer_relay_address = "127.0.0.1:$game_port"
peer_tls_spki_sha256 = "$(pin_b64 "$game_pin")"
dial = true

[game]
referee = "referee@game"
kinds = ["pipopipette", "vyrds"]
EOF
fi
peer_bin="$(cd "$repo" && cargo test -q -p bridge --test "$peer_test" --no-run --message-format=json |
  PEER_TEST="$peer_test" python3 -c 'import json, os, sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("reason") == "compiler-artifact" and m["target"]["name"] == os.environ["PEER_TEST"] and m.get("executable"):
        print(m["executable"])')"

echo "== temp server on 127.0.0.1:$port ($work)"
NO_COLOR=1 "$target_dir/debug/server" --config "$work/server.toml" > "$work/server.log" 2>&1 &
server_pid=$!
wait_for "the bootstrap invite" 30 grep -q 'bootstrap admin invite created' "$work/server.log"
bootstrap="$(sed -n 's/.*bootstrap admin invite created.* payload=\([A-Za-z0-9_-]*\).*/\1/p' "$work/server.log")"

if [[ $scenario == vyrds* ]]; then
  echo "== game server on 127.0.0.1:$game_port and the referee"
  cat >> "$work/game/server.toml" <<EOF

[[federation_link]]
peer_server_id = "chat"
peer_relay_address = "127.0.0.1:$port"
peer_tls_spki_sha256 = "$(pin_b64 "$(logged "$work/server.log" tls_spki_sha256)")"
dial = false
EOF
  NO_COLOR=1 "$target_dir/debug/server" --config "$work/game/server.toml" > "$work/game.log" 2>&1 &
  game_pid=$!
  wait_for "the federation link" 60 grep -q 'federation link established' "$work/game.log"
  cat >> "$work/referee/refereed.toml" <<EOF
relay_address = "127.0.0.1:$game_port"
tls_pin = "$game_pin"
user_id = "referee@game"
log = "refereed=debug,client=warn"

[vyrds]
ruleset = "$vyrds_data/classic.json"
word_lists = ["$word_list"]
EOF
  NO_COLOR=1 "$target_dir/debug/refereed" --config "$work/referee/refereed.toml" > "$work/referee.log" 2>&1 &
  referee_pid=$!
fi
if [[ $scenario == vyrdsstuck ]]; then
  (
    until [[ -e "$work/stop-referee" ]]; do sleep 0.25; done
    kill -STOP "$referee_pid"
    touch "$work/referee-stopped"
    until [[ -e "$work/resume-referee" ]]; do sleep 0.25; done
    kill -CONT "$referee_pid"
  ) &
  referee_switch_pid=$!
fi

echo "== the admin's device on the host"
VYAJENA_PEER_BOOTSTRAP="$bootstrap" VYAJENA_PEER_DIR="$work" \
  "$peer_bin" --ignored --nocapture "$peer_test" > "$work/peer.log" 2>&1 &
peer_pid=$!
wait_for "the invite for bob" 240 test -s "$work/invite.txt" || {
  echo "== peer log"; cat "$work/peer.log"
  exit 1
}

if [[ -x "$adb" ]] && "$adb" devices 2>/dev/null | grep -q "^${device}[[:space:]]"; then
  "$adb" -s "$device" reverse "tcp:$port" "tcp:$port"
  reversed="$port"
fi

echo "== the app on $device"
status=0
(cd "$app_dir" && flutter test "integration_test/$app_test" -d "$device" \
  --dart-define="VYAJENA_INVITE=$(cat "$work/invite.txt")") || status=$?

if [[ $scenario == closeddm ]]; then
  # The server saw the removal call (its log line carries no ids).
  if [[ $status -eq 0 ]] && ! grep -q 'a closed conversation was removed' "$work/server.log"; then
    echo "the server never logged Dms.RemoveClosedDm" >&2
    status=1
  fi
elif [[ $status -eq 0 ]] && ! wait_for "the peer to finish" 30 test -e "$work/done"; then
  status=1
fi
if [[ $status -ne 0 ]]; then
  echo "== peer log"; cat "$work/peer.log"
  echo "== server log"; cat "$work/server.log"
  if [[ $scenario == vyrds* ]]; then
    echo "== game server log"; cat "$work/game.log"
    echo "== referee log"; cat "$work/referee.log"
  fi
fi
exit $status
