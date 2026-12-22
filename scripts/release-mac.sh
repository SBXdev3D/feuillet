#!/bin/bash
# Builds the macOS app and its update files, and optionally attaches them to
# the GitHub release of the current version.
#
#   scripts/release-mac.sh            build into target/release/bundle/
#   scripts/release-mac.sh --upload   also upload to release v<version>
#
# The update archive is signed with the updater's private key, read from
# FEUILLET_UPDATER_KEY or ~/.tauri/feuillet-updater.key (never commit it; its
# public half is in src-tauri/tauri.conf.json). Installed copies of Feuillet
# read latest.json from the newest release and accept only archives signed
# with that key, so losing the key means shipping a new public key by hand.
#
# Set FEUILLET_UPDATE_BASE to serve the archive from elsewhere (for a local
# test of the updater); by default it is the release's download URL.
set -euo pipefail
cd "$(dirname "$0")/.."

upload=false
[[ ${1:-} == --upload ]] && upload=true

key=${FEUILLET_UPDATER_KEY:-$HOME/.tauri/feuillet-updater.key}
[[ -r $key ]] || { echo "release: no updater key at $key" >&2; exit 1; }
version=$(node -p 'require("./package.json").version')
arch=$(uname -m | sed 's/arm64/aarch64/')
base=${FEUILLET_UPDATE_BASE:-https://github.com/SBXdev3D/feuillet/releases/download/v$version}

TAURI_SIGNING_PRIVATE_KEY=$(cat "$key") TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${FEUILLET_UPDATER_KEY_PASSWORD:-}" \
  npm run tauri build -- --bundles app,dmg

bundle=target/release/bundle
out=$bundle/updater
rm -rf "$out" && mkdir -p "$out"
archive="Feuillet_${version}_${arch}.app.tar.gz"
cp "$bundle/macos/Feuillet.app.tar.gz" "$out/$archive"
cp "$bundle/macos/Feuillet.app.tar.gz.sig" "$out/$archive.sig"
cp "$bundle/dmg/Feuillet_${version}_${arch}.dmg" "$out/"

node - "$version" "darwin-$arch" "$base/$archive" "$out/$archive.sig" "$out/latest.json" <<'JS'
const [, , version, platform, url, sigPath, outPath] = process.argv;
const fs = require("fs");
const manifest = {
  version,
  notes: `Feuillet ${version}: see the release notes on GitHub.`,
  pub_date: new Date().toISOString(),
  platforms: { [platform]: { signature: fs.readFileSync(sigPath, "utf8").trim(), url } },
};
fs.writeFileSync(outPath, JSON.stringify(manifest, null, 2) + "\n");
JS

echo "release: built $out:"
ls -1 "$out"
if $upload; then
  gh release upload "v$version" "$out/$archive" "$out/$archive.sig" "$out/Feuillet_${version}_${arch}.dmg" "$out/latest.json" --clobber
  echo "release: uploaded to v$version"
fi
