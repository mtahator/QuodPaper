#!/usr/bin/env bash
# Install a .deb on a bare system with only what it declares, and use what it installed
# (docs/design/install-2026-12-22.md §3). As root in a clean container:
#   docker run --rm -v "$PWD:/w:ro" ubuntu:24.04 bash /w/.github/scripts/check-deb.sh /w/<folder>/*.deb /w/<a>.pdf
set -euo pipefail
deb=$1 pdf=$2
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq
apt-get install -y -qq --no-install-recommends "$deb" >/tmp/apt.log 2>&1 || { tail -20 /tmp/apt.log; exit 1; }
app=/usr/lib/QuodPaper llama=/usr/lib/QuodPaper/llama-cpp-vulkan

echo "== programs it runs"
command -v curl

echo "== every library is found"
bad=0
for f in /usr/bin/quodpaper-reader $(find "$app" -type f \( -name '*.so*' -o -name llama-server \)); do
  if ldd "$f" | grep 'not found' | sed "s|^|$f:|"; then bad=1; fi
done
[ "$bad" = 0 ]

echo "== no library is packed twice"
twice=$(find "$app" -type f -name '*.so*' -exec sha256sum {} + | sort | uniq -w64 -d)
[ -z "$twice" ] || { echo "$twice"; exit 1; }

echo "== llama-server starts, with its processor and Vulkan parts"
"$llama/llama-server" --version
"$llama/llama-server" --list-devices 2>&1 | tail -5

echo "== self-test (no display server is installed by the package)"
apt-get install -y -qq --no-install-recommends xvfb xauth >/dev/null 2>&1
EP_DATA_DIR=/tmp/selftest timeout 300 xvfb-run -a quodpaper-reader --self-test "$pdf"
echo "check-deb: ok"
