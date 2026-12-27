#!/usr/bin/env bash
#
# ONNX Runtime for the Linux app's OCR: Microsoft's release for x86_64 Linux, the version the
# Android app has (onnxruntime-android), downloaded once from GitHub, checked against its SHA-256
# and kept in ~/.cache/hiroi/onnxruntime. Puts its library (libonnxruntime.so), its license (MIT)
# and its third-party notices into DIR, build/onnxruntime by default: where a build run from the
# checkout finds it (rust/crates/hiroi-desktop/src/ocr.rs), and what scripts/linux-app-image.sh
# installs beside the program.
#
# Usage: scripts/onnxruntime-linux.sh [DIR]
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIR="${1:-$REPO_ROOT/build/onnxruntime}"
VERSION=1.32.0
NAME="onnxruntime-linux-x64-$VERSION"
URL="https://github.com/microsoft/onnxruntime/releases/download/v$VERSION/$NAME.tgz"
SHA256=bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503
CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/hiroi/onnxruntime"
ARCHIVE="$CACHE/$NAME.tgz"

if [[ -f "$DIR/libonnxruntime.so" && "$(cat "$DIR/VERSION_NUMBER" 2>/dev/null)" == "$VERSION" ]]; then exit 0; fi
if [[ ! -f "$ARCHIVE" ]] || ! echo "$SHA256  $ARCHIVE" | sha256sum -c --quiet 2>/dev/null; then
  echo "Downloading $NAME.tgz…"
  mkdir -p "$CACHE"
  curl -fsSL -o "$ARCHIVE.part" "$URL"
  echo "$SHA256  $ARCHIVE.part" | sha256sum -c --quiet || { echo "error: $URL isn't the file expected" >&2; rm -f "$ARCHIVE.part"; exit 1; }
  mv "$ARCHIVE.part" "$ARCHIVE"
fi
mkdir -p "$DIR"
tar -xzf "$ARCHIVE" -C "$DIR" --strip-components=1 --no-same-owner \
  "$NAME/lib/libonnxruntime.so.$VERSION" "$NAME/LICENSE" "$NAME/ThirdPartyNotices.txt" "$NAME/VERSION_NUMBER"
mv "$DIR/lib/libonnxruntime.so.$VERSION" "$DIR/libonnxruntime.so"
rmdir "$DIR/lib"
chmod 644 "$DIR/libonnxruntime.so" "$DIR/LICENSE" "$DIR/ThirdPartyNotices.txt" "$DIR/VERSION_NUMBER"
