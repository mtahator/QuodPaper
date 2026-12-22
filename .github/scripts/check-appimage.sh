#!/usr/bin/env bash
# Run an AppImage on a bare system: its self-test, and llama-server with the libraries inside it
# (docs/design/install-2026-12-22.md §3). As root in a clean container, as check-deb.sh.
set -euo pipefail
image=$1 pdf=$2
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
# What every desktop has and an AppImage never brings: graphics and font libraries.
apt-get install -y -qq --no-install-recommends xvfb xauth libgl1 libegl1 libgbm1 libfontconfig1 libfribidi0 libharfbuzz0b >/dev/null 2>&1
cd /tmp
cp "$image" app.AppImage && chmod +x app.AppImage
./app.AppImage --appimage-extract >/dev/null
lib=squashfs-root/usr/lib

echo "== no llama.cpp library is packed twice"
twice=$(find "$lib/QuodPaper" -type f -name '*.so*' -exec sha256sum {} + | sort | uniq -w64 -d)
[ -z "$twice" ] || { echo "$twice"; exit 1; }

echo "== llama-server starts as the app starts it"
LD_LIBRARY_PATH="$PWD/$lib" "$lib/QuodPaper/llama-cpp-vulkan/llama-server" --version

echo "== self-test"
EP_DATA_DIR=/tmp/selftest APPIMAGE_EXTRACT_AND_RUN=1 timeout 300 xvfb-run -a ./app.AppImage --self-test "$pdf"
echo "check-appimage: ok"
