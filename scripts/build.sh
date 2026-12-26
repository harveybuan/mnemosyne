#!/bin/zsh
# Builds "Mnemosyne.app" into build/, or the folder MNEMOSYNE_BUILD names.
# Settings of this Mac, if any, are read from scripts/local.env.
set -e
ROOT=${0:A:h:h}
[[ ! -f $ROOT/scripts/local.env ]] || source "$ROOT/scripts/local.env"
need() { command -v $1 >/dev/null || { print -u2 "$1 is missing. $2"; exit 1 } }
need cargo "Install Rust from https://rustup.rs"
need swift "Install the Xcode command line tools: xcode-select --install"
need iconutil "It is part of macOS: this script only runs on a Mac."
OUT=${MNEMOSYNE_BUILD:-$ROOT/build}; OUT=${OUT:A}
# Without a build folder of one's own, cargo's usual target/ is shared with `cargo test`.
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-${MNEMOSYNE_BUILD:+$OUT/target}}
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target} TMPDIR="$OUT/tmp" MACOSX_DEPLOYMENT_TARGET=13.0
VERSION=$(awk -F'"' '/^version *=/ { print $2; exit }' "$ROOT/Cargo.toml")
mkdir -p "$TMPDIR"
cargo build --release --locked --features custom-protocol --manifest-path "$ROOT/Cargo.toml"
DEST="$OUT/Mnemosyne.app"
bundle_id() { /usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$1/Contents/Info.plist" 2>/dev/null || true }
[[ ! -e $DEST || $(bundle_id "$DEST") == io.github.harveybuan.mnemosyne ]] || { print -u2 "$DEST is not ours. It stays."; exit 1 }
WORK=$(mktemp -d "$OUT/app.XXXXXX"); trap 'rm -rf "$WORK"' EXIT
APP="$WORK/Mnemosyne.app"; mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$CARGO_TARGET_DIR/release/mnemosyne" "$APP/Contents/MacOS/mnemosyne"
cp "$ROOT/scripts/Info.plist" "$APP/Contents/Info.plist"
for key in CFBundleShortVersionString CFBundleVersion; do
  /usr/libexec/PlistBuddy -c "Set :$key $VERSION" "$APP/Contents/Info.plist"
done
I="$TMPDIR/icon.iconset"; rm -rf "$I"; mkdir -p "$I"
swift "$ROOT/scripts/icon.swift" "$TMPDIR/icon.png"
for s in 16 32 128 256 512; do
  sips -z $s $s "$TMPDIR/icon.png" --out "$I/icon_${s}x${s}.png" >/dev/null
  sips -z $((s*2)) $((s*2)) "$TMPDIR/icon.png" --out "$I/icon_${s}x${s}@2x.png" >/dev/null
done
iconutil -c icns "$I" -o "$APP/Contents/Resources/icon.icns"
plutil -lint -s "$APP/Contents/Info.plist"
codesign --force --sign - "$APP"; codesign --verify --strict "$APP"
# The old one goes only when the new one is whole.
[[ ! -e $DEST ]] || mv "$DEST" "$WORK/old.app"
mv "$APP" "$DEST"
print "Built: $DEST"
