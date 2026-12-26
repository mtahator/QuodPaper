#!/usr/bin/env bash
# Sign the packages the app installs by itself (docs/design/updates-2026-12-26.md):
#   bash .github/scripts/sign-packages.sh <folder with the packages>
# Needs TAURI_SIGNING_PRIVATE_KEY (and TAURI_SIGNING_PRIVATE_KEY_PASSWORD). Leaves a .sig beside each.
set -euo pipefail
folder=$(cd "$1" && pwd)
root=$(cd "$(dirname "$0")/../.." && pwd)
pub="$root/hosts/reader/src-tauri/update-key.pub"

if [ ! -s "$pub" ]; then
  echo "::warning::no update key yet: the app offers this version with its page and does not install it"
  exit 0
fi
: "${TAURI_SIGNING_PRIVATE_KEY:?the app expects signed packages: add the secret TAURI_SIGNING_PRIVATE_KEY}"

# The eight bytes that name a key, as minisign writes them (base64 of its text, whose second line is base64).
key_of() { base64 -d <"$1" | sed -n 2p | base64 -d | od -An -tx1 -j2 -N8; }

for kind in x64-setup.exe amd64.AppImage aarch64.dmg; do
  package=$(find "$folder" -maxdepth 1 -name "QuodPaper_*_$kind")
  [ -f "$package" ] || { echo "no package *_$kind to sign"; exit 1; }
  (cd "$root/hosts/reader" && pnpm exec tauri signer sign "$package" >/dev/null)
  [ "$(key_of "$package.sig")" = "$(key_of "$pub")" ] || { echo "signed with another key than the app knows (update-key.pub)"; exit 1; }
  base64 -d <"$package.sig" | grep -q "file:$(basename "$package")\$" || { echo "the signature does not name $package"; exit 1; }
  echo "signed: $(basename "$package")"
done
