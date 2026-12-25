#!/usr/bin/env bash
# Run in the desktop build container (Debian 12) by scripts/package-linux.sh: puts GTK 4 and
# WebKitGTK 6.0 into the AppDir APPDIR, which has Hiroi in usr/bin/hiroi already: every library
# Hiroi and WebKit's processes (WebKitWebProcess, WebKitNetworkProcess, WebKitGPUProcess and the
# injected bundle) need, as Debian 12 has them, but those a desktop has and must be its own
# (AppImage's excludelist: glibc, libstdc++, OpenGL/EGL and the GPU's, libX11, libxcb, Wayland's
# client, ALSA, fontconfig/freetype/harfbuzz, zlib, expat…), into usr/lib; WebKit's processes into
# usr/lib/webkitgtk-6.0; GTK's GSettings schemas. WebKit finds its processes at the folder it was
# built with (PKGLIBEXECDIR, no variable for it outside developer builds): in the copy of
# libwebkitgtk-6.0.so.4 that path is replaced by one of the same length relative to usr/lib, which
# AppRun makes the working folder (so is xdg-dbus-proxy's, bundled too, which WebKit starts in its
# sandbox). The MIME database. No GStreamer plugins: Hiroi plays its sounds itself (cpal), and its
# pages play none.
#   rust/containers/desktop.sh bash containers/appdir.sh /work/build/linux/stage/Hiroi.AppDir
set -euo pipefail
APPDIR="$1"
LIB=/usr/lib/x86_64-linux-gnu
WEBKIT=$LIB/webkitgtk-6.0
RELATIVE=./././././././././././././webkitgtk-6.0
[[ ${#RELATIVE} -eq ${#WEBKIT} ]] || { echo "error: $RELATIVE isn't as long as $WEBKIT" >&2; exit 1; }

# The desktop's own, never bundled: AppImage's excludelist (github.com/AppImageCommunity/pkg2appimage)
EXCLUDED='^(ld-linux.*|libc|libm|libmvec|libdl|libpthread|librt|libresolv|libutil|libanl|libcidn|libnss_.*|libthread_db|libBrokenLocale|libstdc\+\+|libgcc_s|libGL|libEGL|libGLX|libGLdispatch|libOpenGL|libglapi|libgbm|libdrm|libX11|libX11-xcb|libxcb|libxcb-dri2|libxcb-dri3|libICE|libSM|libwayland-client|libasound|libjack|libpipewire-0\.3|libfontconfig|libfreetype|libharfbuzz|libfribidi|libexpat|libz|libuuid|libusb-1\.0|libcom_err|libgpg-error|libgmp)\.so'

mkdir -p "$APPDIR/usr/lib" "$APPDIR/usr/share/glib-2.0/schemas"
rm -rf "$APPDIR/usr/lib/webkitgtk-6.0"
mkdir -p "$APPDIR/usr/lib/webkitgtk-6.0"
for item in WebKitWebProcess WebKitNetworkProcess WebKitGPUProcess injected-bundle; do
  [[ -e "$WEBKIT/$item" ]] && cp -a "$WEBKIT/$item" "$APPDIR/usr/lib/webkitgtk-6.0/"
done

# The libraries, found by ldd from the programs and the bundle
programs=("$APPDIR/usr/bin/hiroi")
while IFS= read -r -d '' file; do programs+=("$file"); done < <(find "$APPDIR/usr/lib/webkitgtk-6.0" -type f -print0)
declare -A copied=()
for program in "${programs[@]}"; do
  while read -r name path; do
    [[ -n "$path" && -f "$path" ]] || continue
    [[ "$name" =~ $EXCLUDED ]] && continue
    [[ -n "${copied[$name]:-}" ]] && continue
    copied[$name]=1
    cp -L "$path" "$APPDIR/usr/lib/$name"
  done < <(ldd "$program" | awk '$2 == "=>" && $3 ~ /^\// { print $1, $3 }')
done
for name in "${!copied[@]}"; do
  if ! ldd "$APPDIR/usr/lib/$name" >/dev/null 2>&1; then echo "warning: ldd fails on $name" >&2; fi
done
echo "$(ls "$APPDIR/usr/lib" | grep -c '\.so') libraries, $(du -sh "$APPDIR/usr/lib" | cut -f1)"

# WebKit's processes relative to the working folder (usr/lib)
perl -pi -e "s|\Q$WEBKIT\E|$RELATIVE|g" "$APPDIR/usr/lib/libwebkitgtk-6.0.so.4"
if grep -qa "$WEBKIT" "$APPDIR/usr/lib/libwebkitgtk-6.0.so.4"; then echo "error: $WEBKIT is still in libwebkitgtk-6.0.so.4" >&2; exit 1; fi
# And xdg-dbus-proxy, which WebKit starts in its sandbox (bubblewrap, the system's) where the pages
# use D-Bus: Debian's beside them, for the GLib inside (the system's would get it too, through
# LD_LIBRARY_PATH, and fail), found relative to usr/lib as they are
PROXY=/usr/bin/xdg-dbus-proxy
PROXY_RELATIVE=.//./././xdg-dbus-proxy
[[ ${#PROXY_RELATIVE} -eq ${#PROXY} ]] || { echo "error: $PROXY_RELATIVE isn't as long as $PROXY" >&2; exit 1; }
cp "$PROXY" "$APPDIR/usr/lib/xdg-dbus-proxy"
while read -r name path; do
  [[ "$name" =~ $EXCLUDED || -e "$APPDIR/usr/lib/$name" ]] || cp -L "$path" "$APPDIR/usr/lib/$name"
done < <(ldd "$PROXY" | awk '$2 == "=>" && $3 ~ /^\// { print $1, $3 }')
perl -pi -e "s|\Q$PROXY\E|$PROXY_RELATIVE|g" "$APPDIR/usr/lib/libwebkitgtk-6.0.so.4"
if grep -qa "$PROXY" "$APPDIR/usr/lib/libwebkitgtk-6.0.so.4"; then echo "error: $PROXY is still in libwebkitgtk-6.0.so.4" >&2; exit 1; fi
for file in "$APPDIR"/usr/lib/libjavascriptcoregtk-6.0.so.1 "$APPDIR"/usr/lib/webkitgtk-6.0/*Process; do
  if grep -qa "$WEBKIT" "$file"; then echo "warning: $file names $WEBKIT" >&2; fi
done

# GTK's settings' schemas (its file dialog's, the colour chooser's…), and the desktop's interface
# settings GDK reads (text scaling, fonts: their defaults where the system has no schema)
cp /usr/share/glib-2.0/schemas/org.gtk.gtk4.*.gschema.xml /usr/share/glib-2.0/schemas/org.gnome.desktop.interface.gschema.xml \
  /usr/share/glib-2.0/schemas/org.gnome.desktop.enums.xml "$APPDIR/usr/share/glib-2.0/schemas/"
glib-compile-schemas "$APPDIR/usr/share/glib-2.0/schemas"
# shared-mime-info's database, which gdk-pixbuf tells PNG from JPEG by (GIO's content types), for a
# system without it (AppRun puts usr/share first in XDG_DATA_DIRS)
mkdir -p "$APPDIR/usr/share/mime"
for file in mime.cache globs globs2 magic aliases subclasses types treemagic XMLnamespaces generic-icons icons; do
  [[ -f "/usr/share/mime/$file" ]] && cp "/usr/share/mime/$file" "$APPDIR/usr/share/mime/"
done
# No GIO modules nor gdk-pixbuf loaders of the system's, made for its own GLib (PNG and JPEG are
# gdk-pixbuf's own)
mkdir -p "$APPDIR/usr/lib/gio/modules" "$APPDIR/usr/lib/gstreamer-1.0"
printf '# no loaders but the built-in ones (PNG, JPEG)\n' > "$APPDIR/usr/lib/gdk-pixbuf-loaders.cache"
# The licences of what's bundled, as Debian has them
mkdir -p "$APPDIR/usr/share/doc"
for name in "${!copied[@]}"; do
  package="$(dpkg -S "$LIB/$name" 2>/dev/null | head -1 | cut -d: -f1)" || true
  [[ -n "$package" && -f "/usr/share/doc/$package/copyright" ]] || continue
  mkdir -p "$APPDIR/usr/share/doc/$package"
  cp "/usr/share/doc/$package/copyright" "$APPDIR/usr/share/doc/$package/"
done
