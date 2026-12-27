#!/usr/bin/env bash
#
# Builds Hiroi for Linux as packages in build/linux/:
#   deb       hiroi_<version>_amd64.deb (Debian 12 and later, Ubuntu 22.04 and later…), installs
#             to /usr: the distribution's GTK 4 and WebKitGTK 6.0
#   rpm       hiroi-<version>-1.x86_64.rpm (Fedora, openSUSE…), the same for rpm's distributions
#   appimage  Hiroi-<version>-x86_64.AppImage, runs as it is on most distributions: GTK 4 and
#             WebKitGTK 6.0 inside it (Debian 12's, from the build container)
# <version> is CHANGELOG.md's newest heading. Hiroi is built in rust/containers' build container
# (scripts/linux-app-image.sh), with translation on the computer: LFM2's model (230 MB) is in the
# packages, Firefox's are downloaded by Hiroi when they're wanted.
#
# Usage: scripts/package-linux.sh [deb] [rpm] [appimage]   (all three without arguments)
# Needs podman; dpkg-deb for the deb, rpmbuild for the rpm, mksquashfs (squashfs-tools) for the
# AppImage, whose runtime (AppImage's type2-runtime) is downloaded once, checked against its
# SHA-256 and kept in ~/.cache/hiroi/tools. scripts/smoke-test-linux.sh tries the AppImage on
# other distributions.
set -euo pipefail
# The packages' folders and files as a system's: rwxr-xr-x, rw-r--r--
umask 022
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
source "$REPO_ROOT/scripts/linux-app-image.sh"

KINDS=("$@")
[[ ${#KINDS[@]} -eq 0 ]] && KINDS=(deb rpm appimage)
for kind in "${KINDS[@]}"; do
  case "$kind" in
    deb) command -v dpkg-deb >/dev/null || { echo "error: the deb needs dpkg-deb" >&2; exit 1; } ;;
    rpm) command -v rpmbuild >/dev/null || { echo "error: the rpm needs rpmbuild" >&2; exit 1; } ;;
    appimage) command -v mksquashfs >/dev/null || { echo "error: the AppImage needs mksquashfs (squashfs-tools)" >&2; exit 1; } ;;
    *) echo "usage: $0 [deb] [rpm] [appimage]" >&2; exit 1 ;;
  esac
done

build_hiroi
OUT="$REPO_ROOT/build/linux"
mkdir -p "$OUT"
# In the worktree, where the build container sees it (rust/containers/desktop.sh mounts it at /work)
STAGE="$OUT/stage"
rm -rf "$STAGE"
mkdir -p "$STAGE"
# HIROI_KEEP_STAGE=1 keeps it, to look into
[[ -n "${HIROI_KEEP_STAGE:-}" ]] || trap 'rm -rf "$STAGE"' EXIT

# The deb's maintainer's address: HIROI_MAINTAINER, else whoever builds it, as git knows them
MAINTAINER="${HIROI_MAINTAINER:-$(git -C "$REPO_ROOT" config user.name 2>/dev/null || echo Hiroi) <$(git -C "$REPO_ROOT" config user.email 2>/dev/null || echo hiroi@localhost)>}"
LONG_DESCRIPTION="Hiroi reads the Japanese on the screen with OCR (PaddleOCR), looks up the words
clicked in Yomitan dictionaries, makes Anki cards from them, marks the words you know, and
translates sentences with Firefox's models or LFM2 on the computer, or online services."
# The distribution's libraries the program links (GTK 4.8 and WebKitGTK 2.40 or later)
DEB_DEPENDS="libgtk-4-1 (>= 4.8), libwebkitgtk-6.0-4 (>= 2.40), libjavascriptcoregtk-6.0-1 (>= 2.40), libasound2 (>= 1.0.16), libc6 (>= 2.36), libgcc-s1, libstdc++6 (>= 12)"

deb() {
  local root="$STAGE/deb"
  install_tree "$root" /usr
  # Debian's places: the license as copyright, none in /usr/share/licenses
  install -Dm644 "$REPO_ROOT/LICENSE" "$root/usr/share/doc/hiroi/copyright"
  rm -rf "$root/usr/share/licenses"
  mkdir -p "$root/DEBIAN"
  cat > "$root/DEBIAN/control" <<CONTROL
Package: hiroi
Version: $HIROI_VERSION
Architecture: amd64
Maintainer: $MAINTAINER
Installed-Size: $(du -sk "$root/usr" | cut -f1)
Depends: $DEB_DEPENDS
Recommends: bubblewrap
Suggests: spectacle | grim | gnome-screenshot
Section: education
Priority: optional
Homepage: https://github.com/kvth/hiroi
Description: $DESCRIPTION
$(sed 's/^/ /' <<<"$LONG_DESCRIPTION")
CONTROL
  # The menu entries' cache, as other packages leave it to triggers (desktop-file-utils, KDE's)
  dpkg-deb --root-owner-group -Zxz --build "$root" "$OUT/hiroi_${HIROI_VERSION}_amd64.deb"
}

rpm_package() {
  local top="$STAGE/rpm"
  mkdir -p "$top/SPECS" "$top/BUILDROOT" "$top/RPMS"
  local tree="$STAGE/rpm-tree"
  install_tree "$tree" /usr
  cat > "$top/SPECS/hiroi.spec" <<SPEC
Name: hiroi
Version: $HIROI_VERSION
Release: 1
Summary: $DESCRIPTION
License: GPL-3.0-or-later
URL: https://github.com/kvth/hiroi
# Its libraries (GTK 4, WebKitGTK 6.0, ALSA, libstdc++) are found by rpm in the program
AutoReqProv: yes
Recommends: bubblewrap
%global debug_package %{nil}
%global __strip /bin/true
%global _build_id_links none
# ONNX Runtime's library is Hiroi's own (loaded by its path), not one for other packages
%global __provides_exclude_from ^/usr/lib/hiroi/.*$
%global __requires_exclude_from ^/usr/lib/hiroi/.*$

%description
$LONG_DESCRIPTION

%install
cp -a "$tree/." %{buildroot}/

%files
%license /usr/share/licenses/hiroi/LICENSE
/usr/bin/hiroi
/usr/lib/hiroi
/usr/share/hiroi
/usr/share/applications/io.github.kvth.hiroi.desktop
/usr/share/icons/hicolor/scalable/apps/io.github.kvth.hiroi.svg
/usr/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png
SPEC
  # A database of its own: the build machine's (if it has one) isn't needed, nor any package in it
  rpmbuild --quiet -bb --nodeps --define "_topdir $top" --define "_rpmdir $top/RPMS" --define "_dbpath $top/db" \
    --define "_binary_payload w19.zstdio" "$top/SPECS/hiroi.spec"
  mv "$top/RPMS/x86_64/hiroi-$HIROI_VERSION-1.x86_64.rpm" "$OUT/"
}

appimage() {
  local dir="$STAGE/Hiroi.AppDir"
  install_tree "$dir" /usr hiroi
  # GTK 4 and WebKitGTK 6.0 from the build container, WebKit's processes found relative to usr/lib
  "$REPO_ROOT/rust/containers/desktop.sh" bash containers/appdir.sh "/work/build/linux/stage/Hiroi.AppDir"
  cat > "$dir/AppRun" <<'RUN'
#!/bin/sh
# Hiroi with the GTK 4 and WebKitGTK 6.0 inside the AppImage: their libraries first, their
# settings' schemas, none of the system's GIO modules, gdk-pixbuf loaders or GStreamer plugins
# (made for its own GLib), and the working folder usr/lib, which WebKit finds its processes from
# (Hiroi takes the files it's given from HIROI_CWD, the folder it was started in).
HERE="$(dirname "$(readlink -f "$0")")"
export HIROI_APPIMAGE=1 HIROI_CWD="$PWD"
# As they were, for the system's programs Hiroi starts (Spectacle, notify-send, the browser…)
for name in LD_LIBRARY_PATH GSETTINGS_SCHEMA_DIR GIO_MODULE_DIR GDK_PIXBUF_MODULE_FILE GST_PLUGIN_SYSTEM_PATH_1_0 XDG_DATA_DIRS; do
  eval "[ -n \"\${$name+set}\" ] && export HIROI_HOST_$name=\"\$$name\""
done
export LD_LIBRARY_PATH="$HERE/usr/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export GSETTINGS_SCHEMA_DIR="$HERE/usr/share/glib-2.0/schemas"
export GIO_MODULE_DIR="$HERE/usr/lib/gio/modules"
export GDK_PIXBUF_MODULE_FILE="$HERE/usr/lib/gdk-pixbuf-loaders.cache"
export GST_PLUGIN_SYSTEM_PATH_1_0="$HERE/usr/lib/gstreamer-1.0"
export XDG_DATA_DIRS="$HERE/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
# WebKit runs its pages in bubblewrap's sandbox: the system's bwrap, if it has one (xdg-dbus-proxy
# is the AppImage's)
[ -x /usr/bin/bwrap ] || export WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
cd "$HERE/usr/lib" || exit 1
exec "$HERE/usr/bin/hiroi" "$@"
RUN
  chmod +x "$dir/AppRun"
  # KWin's screenshots go by the menu entry's program, which an AppImage isn't: Spectacle's then
  menu_entry hiroi io.github.kvth.hiroi | grep -v '^X-KDE-DBUS-Restricted-Interfaces\|^# KWin\|^# that the program' > "$dir/io.github.kvth.hiroi.desktop"
  cp "$ICON_SVG" "$dir/io.github.kvth.hiroi.svg"
  cp "$dir/usr/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png" "$dir/.DirIcon"

  local runtime="$HOME/.cache/hiroi/tools/runtime-x86_64-20251108"
  local sha=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d
  if [[ ! -f "$runtime" ]] || ! echo "$sha  $runtime" | sha256sum -c --quiet 2>/dev/null; then
    mkdir -p "$(dirname "$runtime")"
    curl -fsSL -o "$runtime.part" https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
    echo "$sha  $runtime.part" | sha256sum -c --quiet || { echo "error: AppImage's runtime isn't the one expected" >&2; rm -f "$runtime.part"; exit 1; }
    mv "$runtime.part" "$runtime"
  fi
  local target="$OUT/Hiroi-$HIROI_VERSION-x86_64.AppImage"
  mksquashfs "$dir" "$STAGE/hiroi.squashfs" -root-owned -noappend -comp zstd -Xcompression-level 19 -quiet -no-progress
  cat "$runtime" "$STAGE/hiroi.squashfs" > "$target"
  chmod +x "$target"
}

for kind in "${KINDS[@]}"; do
  case "$kind" in
    deb) deb ;;
    rpm) rpm_package ;;
    appimage) appimage ;;
  esac
done
ls -l "$OUT"
