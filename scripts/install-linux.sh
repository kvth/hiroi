#!/usr/bin/env bash
#
# Builds Hiroi for Linux and installs it for you alone, under ~/.local (or $PREFIX): the program,
# its models (OCR, LFM2) and ONNX Runtime in lib/hiroi, a `hiroi` command in bin, and a menu entry
# whose "Read the screen" action can get a shortcut (KDE: System Settings → Shortcuts → Hiroi). It uses the
# system's GTK 4 and WebKitGTK 6.0 (Debian/Ubuntu: libgtk-4-1 libwebkitgtk-6.0-4; Fedora: gtk4
# webkitgtk6.0).
#
# Usage: scripts/install-linux.sh [--uninstall]
# Needs podman (Hiroi is built in rust/containers' build container). Packages for other
# computers: scripts/package-linux.sh.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
APP="$PREFIX/lib/hiroi"
BIN="$PREFIX/bin/hiroi"
DESKTOP="$PREFIX/share/applications/io.github.kvth.hiroi.desktop"
ICON="$PREFIX/share/icons/hicolor/scalable/apps/io.github.kvth.hiroi.svg"
ICON_PNG="$PREFIX/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png"

if [[ "${1:-}" == "--uninstall" ]]; then
  "$BIN" --quit 2>/dev/null || true
  rm -rf "$APP" "$BIN" "$DESKTOP" "$ICON" "$ICON_PNG"
  echo "Removed Hiroi from $PREFIX (its settings, dictionaries and translation models stay in ~/.config/hiroi and ~/.local/share/hiroi)"
  exit 0
fi

source "$REPO_ROOT/scripts/linux-app-image.sh"
build_hiroi
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
install_tree "$STAGE" /hiroi "$APP/bin/hiroi"

# A running Hiroi is the old one: stop it, so the next start is the new one
"$BIN" --quit 2>/dev/null || true
rm -rf "$APP"
mkdir -p "$(dirname "$APP")" "$(dirname "$BIN")" "$(dirname "$DESKTOP")" "$(dirname "$ICON")" "$(dirname "$ICON_PNG")"
mv "$STAGE/hiroi/share/applications/io.github.kvth.hiroi.desktop" "$DESKTOP"
mv "$STAGE/hiroi/share/icons/hicolor/scalable/apps/io.github.kvth.hiroi.svg" "$ICON"
mv "$STAGE/hiroi/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png" "$ICON_PNG"
rm -rf "$STAGE/hiroi/share/applications" "$STAGE/hiroi/share/icons"
mv "$STAGE/hiroi" "$APP"
ln -sf "$APP/bin/hiroi" "$BIN"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$(dirname "$DESKTOP")" || true
# KDE reads menu entries from its cache: KWin finds Hiroi's (and lets it take screenshots) once it's in there
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

echo "Installed Hiroi $HIROI_VERSION in $APP"
echo "Give \"$APP/bin/hiroi --capture\" a shortcut (KDE: System Settings → Shortcuts → Hiroi → Read the screen)."
