#!/usr/bin/env bash
# Downloads the prebuilt PDFium shared library for this platform into vendor/pdfium/.
#
#   scripts/fetch-pdfium.sh            # detect the platform
#   scripts/fetch-pdfium.sh mac-x64    # force one (mac-arm64, mac-x64, mac-univ, linux-x64, linux-arm64)
#
# The PDFium build is pinned to match the `pdfium_*` feature of pdfium-render in
# crates/feuillet-core/Cargo.toml. Bump both together.
set -euo pipefail

PDFIUM_BUILD="8179"
BASE_URL="https://github.com/bblanchon/pdfium-binaries/releases/download/chromium%2F${PDFIUM_BUILD}"

root="$(cd "$(dirname "$0")/.." && pwd)"
dest="$root/vendor/pdfium"

platform="${1:-}"
if [[ -z "$platform" ]]; then
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) platform="mac-arm64" ;;
    Darwin-x86_64) platform="mac-x64" ;;
    Linux-x86_64) platform="linux-x64" ;;
    Linux-aarch64 | Linux-arm64) platform="linux-arm64" ;;
    *) echo "Unsupported platform: $(uname -s)-$(uname -m). Pass one explicitly." >&2; exit 1 ;;
  esac
fi

case "$platform" in
  mac-*) lib="libpdfium.dylib" ;;
  linux-*) lib="libpdfium.so" ;;
  *) echo "Unknown platform '$platform'. On Windows use scripts/fetch-pdfium.ps1." >&2; exit 1 ;;
esac

stamp="$dest/.build"
if [[ -f "$dest/$lib" && -f "$stamp" && "$(cat "$stamp")" == "$PDFIUM_BUILD-$platform" ]]; then
  echo "PDFium $PDFIUM_BUILD ($platform) already in vendor/pdfium"
  exit 0
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

echo "Downloading PDFium $PDFIUM_BUILD for $platform..."
curl -fsSL "$BASE_URL/pdfium-$platform.tgz" -o "$tmp/pdfium.tgz"
tar -xzf "$tmp/pdfium.tgz" -C "$tmp"

rm -rf "$dest"
mkdir -p "$dest"
cp "$tmp/lib/$lib" "$dest/$lib"
cp "$tmp/LICENSE" "$dest/LICENSE"
echo "$PDFIUM_BUILD-$platform" > "$stamp"
echo "PDFium installed: vendor/pdfium/$lib"
