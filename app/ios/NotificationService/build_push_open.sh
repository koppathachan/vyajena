#!/bin/sh
# game-push (design D11): builds the `push-open` static library the extension
# links, for the SDK being built (device or arm64 simulator), into
# $CONFIGURATION_TEMP_DIR/push-open (NotificationService.xcconfig links it from
# there). Run by the extension target's "Build push-open" phase.
set -eu

export PATH="$HOME/.cargo/bin:$PATH"
root="$SRCROOT/../.."
case "$PLATFORM_NAME" in
  iphonesimulator) target=aarch64-apple-ios-sim ;;
  *) target=aarch64-apple-ios ;;
esac

# cargokit adds the bridge's target only in its own phase, which may run after
# this one; a fresh toolchain (CI) has the host target alone.
rustup target list --installed | grep -qx "$target" || rustup target add "$target"

cd "$root"
cargo build -p push-open --lib --release --target "$target"
target_dir=$(cargo metadata --format-version 1 --no-deps |
  sed -n 's/.*"target_directory":"\([^"]*\)".*/\1/p')
out="$CONFIGURATION_TEMP_DIR/push-open"
mkdir -p "$out"
cp "$target_dir/$target/release/libpush_open.a" "$out/libpush_open.a"
