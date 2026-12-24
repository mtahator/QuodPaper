#!/usr/bin/env bash
# Install the .dmg as a person does and use what it installed (docs/design/macos-2026-12-24.md §7):
#   bash .github/scripts/check-dmg.sh target/release/bundle/dmg/*.dmg fixtures/documents/product-manual.pdf
# Leaves the app in $INSTALL_TO (a new temporary folder without it).
set -euo pipefail
trap 'echo "check-dmg: failed at line $LINENO: $BASH_COMMAND"' ERR
dmg=$1 pdf=$2
to=${INSTALL_TO:-$(mktemp -d)}
app="$to/QuodPaper.app"

echo "== the image opens, and offers the Applications folder"
hdiutil verify "$dmg" 2>&1 | tail -1
image=$(mktemp -d)
hdiutil attach -nobrowse -readonly -mountpoint "$image" "$dmg"
trap 'hdiutil detach -quiet "$image" || true' EXIT
[ "$(readlink "$image/Applications")" = /Applications ]
mkdir -p "$to"
ditto "$image/QuodPaper.app" "$app"
main="$app/Contents/MacOS/quodpaper-reader" res="$app/Contents/Resources"
llama="$res/llama-cpp-metal"

echo "== signature (ad hoc) holds for the app and all it packs"
codesign --verify --deep --strict --verbose=2 "$app"
codesign -d --entitlements - "$main" 2>/dev/null | grep -q disable-library-validation

echo "== Info.plist"
plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$app/Contents/Info.plist"; }
needs=$(plist LSMinimumSystemVersion)
echo "$(plist CFBundleIdentifier) $(plist CFBundleShortVersionString), macOS $needs or later"
[ "$needs" = 14.0 ]
plist CFBundleDocumentTypes | grep -qi pdf

echo "== every program and library: Apple Silicon, runs on macOS $needs, and all it loads is there"
bad=0
while IFS= read -r f; do
  file -b "$f" | grep -q Mach-O || continue
  lipo -archs "$f" | grep -qw arm64 || { echo "$f: not for Apple Silicon"; bad=1; }
  min=$(vtool -show-build "$f" | awk '/minos/ { print $2; exit }')
  [ "$(printf '%s\n' "$min" "$needs" | sort -V | tail -1)" = "$needs" ] || { echo "$f: needs macOS $min"; bad=1; }
  while IFS= read -r lib; do
    case $lib in
      /usr/lib/* | /System/*) ;;
      @rpath/* | @loader_path/* | @executable_path/*) [ -e "$(dirname "$f")/${lib##*/}" ] || { echo "$f: $lib is not there"; bad=1; } ;;
      *) echo "$f: $lib is outside the app"; bad=1 ;;
    esac
  done < <(otool -L "$f" | tail -n +2 | awk '{ print $1 }' | grep -vxF "$(otool -D "$f" | tail -n +2 | grep . || echo -)" || true)
done < <(find "$app" -type f)
[ "$bad" = 0 ]

echo "== llama-server starts, with its processor and Metal parts"
"$llama/llama-server" --version
"$llama/llama-server" --list-devices 2>&1 | tail -5

echo "== self-test"
work=$(mktemp -d)
EP_KEYSTORE=memory EP_DATA_DIR="$work" "$main" --self-test "$pdf"
echo "check-dmg: ok ($app)"
