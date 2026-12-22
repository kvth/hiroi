#!/usr/bin/env bash
#
# Builds Hiroi for Linux as packages, each with its own Java runtime, in build/linux/:
#   deb       hiroi_<version>_amd64.deb (Debian, Ubuntu…), installs to /opt/hiroi
#   rpm       hiroi-<version>-1.x86_64.rpm (Fedora, openSUSE…), installs to /opt/hiroi
#   appimage  Hiroi-<version>-x86_64.AppImage, runs as it is on most distributions
# <version> is CHANGELOG.md's newest heading.
#
# Usage: scripts/package-linux.sh [deb] [rpm] [appimage]   (all three without arguments)
# Needs a JDK 21 with jpackage; dpkg-deb and fakeroot for the deb, rpmbuild for the rpm,
# mksquashfs (squashfs-tools) for the AppImage, whose runtime (AppImage's type2-runtime) is
# downloaded once, checked against its SHA-256 and kept in ~/.cache/hiroi/tools.
set -euo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$REPO_ROOT/scripts/linux-app-image.sh"

KINDS=("$@")
[[ ${#KINDS[@]} -eq 0 ]] && KINDS=(deb rpm appimage)
for kind in "${KINDS[@]}"; do
  case "$kind" in
    deb) command -v dpkg-deb >/dev/null && command -v fakeroot >/dev/null || { echo "error: the deb needs dpkg-deb and fakeroot" >&2; exit 1; } ;;
    rpm) command -v rpmbuild >/dev/null || { echo "error: the rpm needs rpmbuild" >&2; exit 1; } ;;
    appimage) command -v mksquashfs >/dev/null || { echo "error: the AppImage needs mksquashfs (squashfs-tools)" >&2; exit 1; } ;;
    *) echo "usage: $0 [deb] [rpm] [appimage]" >&2; exit 1 ;;
  esac
done

OUT="$REPO_ROOT/build/linux"
mkdir -p "$OUT"
STAGE="$(mktemp -d)"
trap 'rm -rf "$STAGE"' EXIT
build_app_image "$STAGE/image"
APP_IMAGE="$STAGE/image/hiroi"

# The icon as a PNG, for jpackage and the AppImage
ICON_SVG="$REPO_ROOT/desktop/linux/io.github.kvth.hiroi.svg"
ICON_PNG="$STAGE/hiroi.png"
if command -v rsvg-convert >/dev/null; then rsvg-convert -w 256 -h 256 "$ICON_SVG" -o "$ICON_PNG"
elif command -v inkscape >/dev/null; then inkscape "$ICON_SVG" -w 256 -h 256 -o "$ICON_PNG" >/dev/null 2>&1
else convert -background none -density 512 "$ICON_SVG" -resize 256x256 "$ICON_PNG"
fi

# The deb's maintainer's address: HIROI_MAINTAINER, else whoever builds it, as git knows them
MAINTAINER="${HIROI_MAINTAINER:-$(git -C "$REPO_ROOT" config user.email 2>/dev/null || echo hiroi@localhost)}"
DESCRIPTION="Reads Japanese on the screen with OCR and looks its words up, with Anki"

# deb and rpm: jpackage's, with Hiroi's own menu entry (its Read the screen action, and KWin's
# leave to take screenshots) in place of the one jpackage would write
linux_package() {
  local type="$1"
  local resources="$STAGE/resources-$type"
  mkdir -p "$resources"
  menu_entry /opt/hiroi/bin/hiroi /opt/hiroi/lib/hiroi.png > "$resources/hiroi.desktop"
  "$JPACKAGE" --type "$type" --dest "$OUT" --app-image "$APP_IMAGE" --name hiroi --app-version "$HIROI_VERSION" \
    --description "$DESCRIPTION" --vendor Hiroi --license-file "$REPO_ROOT/LICENSE" \
    --icon "$ICON_PNG" --resource-dir "$resources" \
    --linux-package-name hiroi --linux-shortcut --linux-menu-group Education --linux-app-category education \
    --linux-deb-maintainer "$MAINTAINER" --linux-rpm-license-type GPLv3
}

appimage() {
  local dir="$STAGE/Hiroi.AppDir"
  mkdir -p "$dir/usr/lib"
  cp -a "$APP_IMAGE" "$dir/usr/lib/hiroi"
  cat > "$dir/AppRun" <<'RUN'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/lib/hiroi/bin/hiroi" "$@"
RUN
  chmod +x "$dir/AppRun"
  menu_entry hiroi io.github.kvth.hiroi | grep -v '^X-KDE-DBUS-Restricted-Interfaces' > "$dir/io.github.kvth.hiroi.desktop"
  cp "$ICON_SVG" "$dir/io.github.kvth.hiroi.svg"
  cp "$ICON_PNG" "$dir/.DirIcon"

  local runtime="$HOME/.cache/hiroi/tools/runtime-x86_64-20251108"
  local sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
  if [[ ! -f "$runtime" ]] || ! echo "$sha  $runtime" | sha256sum -c --quiet 2>/dev/null; then
    mkdir -p "$(dirname "$runtime")"
    curl -fsSL -o "$runtime.part" https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
    echo "$sha  $runtime.part" | sha256sum -c --quiet || { echo "error: AppImage's runtime isn't the one expected" >&2; rm -f "$runtime.part"; exit 1; }
    mv "$runtime.part" "$runtime"
  fi
  local target="$OUT/Hiroi-$HIROI_VERSION-x86_64.AppImage"
  mksquashfs "$dir" "$STAGE/hiroi.squashfs" -root-owned -noappend -comp zstd -quiet
  cat "$runtime" "$STAGE/hiroi.squashfs" > "$target"
  chmod +x "$target"
}

for kind in "${KINDS[@]}"; do
  case "$kind" in
    deb) linux_package deb ;;
    rpm) linux_package rpm ;;
    appimage) appimage ;;
  esac
done
ls -l "$OUT"
