#!/bin/zsh
# Puts the built app into /Applications. Another app of the same name is never replaced,
# and the installed one comes back if anything fails on the way.
set -e
ROOT=${0:A:h:h}
[[ ! -f $ROOT/scripts/local.env ]] || source "$ROOT/scripts/local.env"
OUT=${MNEMOSYNE_BUILD:-$ROOT/build}; APP="${OUT:A}/Mnemosyne.app"
FOLDER="${MNEMOSYNE_APPLICATIONS:-/Applications}"; DEST="$FOLDER/Mnemosyne.app"
ours() { [[ $(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$1/Contents/Info.plist" 2>/dev/null) == io.github.harveybuan.mnemosyne ]] }
[[ -d $APP ]] || { print -u2 "Build it first: scripts/build.sh"; exit 1 }
ours "$APP" || { print -u2 "$APP is not Mnemosyne."; exit 1 }
if [[ -e $DEST ]]; then
  ours "$DEST" || { print -u2 "$DEST is another app. It stays."; exit 1 }
  ! pgrep -qf "$DEST/Contents/MacOS/mnemosyne" || { print -u2 "Quit Mnemosyne first."; exit 1 }
fi
WORK=$(mktemp -d "$FOLDER/.mnemosyne.XXXXXX")
finish() {
  [[ -e $DEST || ! -e $WORK/old.app ]] || mv "$WORK/old.app" "$DEST"
  # If even that failed, the old app stays where it can be found.
  [[ -e $DEST || ! -e $WORK/old.app ]] || { print -u2 "The former app is in $WORK"; return }
  rm -rf "$WORK"
}
trap finish EXIT; trap 'exit 130' INT TERM HUP
ditto "$APP" "$WORK/new.app"; codesign --verify --strict "$WORK/new.app"; ours "$WORK/new.app"
[[ ! -e $DEST ]] || mv "$DEST" "$WORK/old.app"
mv "$WORK/new.app" "$DEST"
print "Installed: $DEST"
