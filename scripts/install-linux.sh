#!/usr/bin/env bash
#
# Builds Hiroi for Linux and installs it for you alone, under ~/.local (or $PREFIX): the app with
# its own Java runtime (jpackage) in lib/hiroi, a `hiroi` command in bin, and a menu entry whose
# "Read the screen" action can get a shortcut (KDE: System Settings → Shortcuts → Hiroi).
#
# Usage: scripts/install-linux.sh [--uninstall]
# Needs a JDK 21 (JAVA_HOME, or /usr/lib/jvm/java-21-openjdk-amd64) with jpackage. Packages for
# other computers: scripts/package-linux.sh.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
PREFIX="${PREFIX:-$HOME/.local}"
APP="$PREFIX/lib/hiroi"
BIN="$PREFIX/bin/hiroi"
DESKTOP="$PREFIX/share/applications/io.github.kvth.hiroi.desktop"
ICON="$PREFIX/share/icons/hicolor/scalable/apps/io.github.kvth.hiroi.svg"

if [[ "${1:-}" == "--uninstall" ]]; then
  "$BIN" --quit 2>/dev/null || true
  rm -rf "$APP" "$BIN" "$DESKTOP" "$ICON"
  echo "Removed Hiroi from $PREFIX (its settings and dictionaries stay in ~/.config/hiroi and ~/.local/share/hiroi)"
  exit 0
fi

source "$REPO_ROOT/scripts/linux-app-image.sh"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
build_app_image "$STAGE"

# A running Hiroi is the old one: stop it, so the next start is the new one
"$BIN" --quit 2>/dev/null || true
rm -rf "$APP"
mkdir -p "$(dirname "$APP")" "$(dirname "$BIN")" "$(dirname "$DESKTOP")" "$(dirname "$ICON")"
mv "$STAGE/hiroi" "$APP"
ln -sf "$APP/bin/hiroi" "$BIN"
menu_entry "$APP/bin/hiroi" io.github.kvth.hiroi > "$DESKTOP"
cp "$REPO_ROOT/desktop/linux/io.github.kvth.hiroi.svg" "$ICON"
command -v update-desktop-database >/dev/null && update-desktop-database -q "$(dirname "$DESKTOP")" || true
# KDE reads menu entries from its cache: KWin finds Hiroi's (and lets it take screenshots) once it's in there
command -v kbuildsycoca6 >/dev/null && kbuildsycoca6 >/dev/null 2>&1 || true

echo "Installed Hiroi in $APP"
echo "Give \"$APP/bin/hiroi --capture\" a shortcut (KDE: System Settings → Shortcuts → Hiroi → Read the screen)."
