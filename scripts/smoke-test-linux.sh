#!/usr/bin/env bash
#
# Tries the AppImage on other distributions: its `--self-test` (rust/crates/hiroi-desktop's README,
# "Self-test": the window's pages, the example dictionary imported, OCR of a page and the overlay)
# in a clean container of each, headless on Weston, with an empty data folder. A container gets
# only what any desktop has and the AppImage doesn't bundle (Mesa's OpenGL, ALSA's library, fonts
# with Japanese, D-Bus) and Weston; the repository is mounted read-only at /work, where the
# self-test finds its picture and the example dictionary. Images not here yet are pulled, and
# removed again afterwards; each run's snapshots and report go to build/linux/smoke/<name>.
#
# Usage: scripts/smoke-test-linux.sh [APPIMAGE] [IMAGE…]
#   APPIMAGE  build/linux/Hiroi-<version>-x86_64.AppImage by default (scripts/package-linux.sh appimage)
#   IMAGE…    fedora:latest, ubuntu:26.04 (the LTS) and debian:12 by default
#   HIROI_SMOKE_SANDBOX=1  privileged containers, where bubblewrap works, so WebKit's processes
#                          start in its sandbox as on a desktop (else WebKit leaves it out in a
#                          container), if xdg-dbus-proxy is there too (AppRun checks): with
#   HIROI_SMOKE_PACKAGES   more packages to install, e.g. xdg-dbus-proxy
#   HIROI_SMOKE_INSTALL=1  the deb (apt) or the rpm (dnf) of build/linux installed instead, with the
#                          distribution's GTK 4 and WebKitGTK, and /usr/bin/hiroi's self-test
#   HIROI_SELF_TEST_*      passed on to the self-test, e.g. HIROI_SELF_TEST_TRANSLATION=firefox,lfm2
set -uo pipefail
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
APPIMAGE="${1:-}"
if [[ -z "$APPIMAGE" ]]; then
  APPIMAGE="$(ls -t "$REPO_ROOT"/build/linux/Hiroi-*-x86_64.AppImage 2>/dev/null | head -1)"
fi
[[ -f "$APPIMAGE" ]] || { echo "error: no AppImage (scripts/package-linux.sh appimage)" >&2; exit 1; }
APPIMAGE="$(readlink -f "$APPIMAGE")"
shift || true
IMAGES=("$@")
[[ ${#IMAGES[@]} -eq 0 ]] && IMAGES=(registry.fedoraproject.org/fedora:latest docker.io/library/ubuntu:26.04 docker.io/library/debian:12)
OUT="$REPO_ROOT/build/linux/smoke"
PRIVILEGED=()
[[ "${HIROI_SMOKE_SANDBOX:-}" == 1 ]] && PRIVILEGED=(--privileged)
SELF_TEST_ENV=()
while IFS= read -r name; do SELF_TEST_ENV+=(-e "$name"); done < <(compgen -e | grep '^HIROI_SELF_TEST_' || true)

# What a desktop has, by package manager
SETUP='
if command -v dnf >/dev/null; then
  dnf install -y -q --setopt=install_weak_deps=False weston dbus-daemon google-noto-sans-cjk-fonts \
    mesa-libEGL mesa-libGL mesa-libgbm mesa-dri-drivers alsa-lib bubblewrap $EXTRA >/dev/null
elif command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  apt-get install -y -qq --no-install-recommends weston dbus fonts-noto-cjk libegl1 libegl-mesa0 libgl1 \
    libgl1-mesa-dri libgbm1 bubblewrap $EXTRA >/dev/null
  apt-get install -y -qq --no-install-recommends libasound2t64 >/dev/null 2>&1 || apt-get install -y -qq --no-install-recommends libasound2 >/dev/null
fi
'
INSTALL='
if command -v dnf >/dev/null; then
  dnf install -y -q --setopt=install_weak_deps=False /packages/hiroi-*.x86_64.rpm >/dev/null || exit 3
else
  apt-get install -y -qq --no-install-recommends /packages/hiroi_*_amd64.deb >/dev/null || exit 3
fi
'
RUN='
export XDG_RUNTIME_DIR=/tmp/xdg; mkdir -p -m 700 $XDG_RUNTIME_DIR
weston --backend=headless-backend.so --socket=wayland-test --width=1920 --height=1080 --idle-time=0 >/tmp/weston.log 2>&1 &
sleep 2
. /etc/os-release
echo "== $PRETTY_NAME"
if [ "$HIROI" = /usr/bin/hiroi ]; then
  rpm -q gtk4 webkitgtk6.0 2>/dev/null || dpkg-query -W libgtk-4-1 libwebkitgtk-6.0-4 2>/dev/null
fi
WAYLAND_DISPLAY=wayland-test GTK_A11Y=none GSK_RENDERER=cairo WEBKIT_DISABLE_DMABUF_RENDERER=1 \
  dbus-run-session -- $HIROI --self-test /out > /out/self-test.log 2>&1
status=$?
grep -E "Bubblewrap|sandbox|error|Error|failed|FAILED|self-test|overlay window" /out/self-test.log | grep -v "^  " | head -20
tail -5 /out/self-test.log
exit $status
'

HIROI="/hiroi.AppImage --appimage-extract-and-run"
MOUNTS=(-v "$APPIMAGE:/hiroi.AppImage:ro")
if [[ "${HIROI_SMOKE_INSTALL:-}" == 1 ]]; then
  HIROI=/usr/bin/hiroi
  MOUNTS=(-v "$REPO_ROOT/build/linux:/packages:ro")
  SETUP="$SETUP$INSTALL"
fi

declare -A RESULTS=()
for image in "${IMAGES[@]}"; do
  name="$(basename "$image" | tr ':' '-')"
  pulled=""
  if ! podman image exists "$image"; then
    podman pull -q "$image" >/dev/null || { RESULTS[$name]="couldn't pull $image"; continue; }
    pulled=1
  fi
  rm -rf "${OUT:?}/$name"
  mkdir -p "$OUT/$name"
  started=$SECONDS
  podman run --rm "${PRIVILEGED[@]}" "${SELF_TEST_ENV[@]}" -e EXTRA="${HIROI_SMOKE_PACKAGES:-}" -e HIROI="$HIROI" "${MOUNTS[@]}" -v "$REPO_ROOT:/work:ro" -v "$OUT/$name:/out" \
    "$image" bash -c "$SETUP$RUN"
  status=$?
  RESULTS[$name]="$([[ $status -eq 0 ]] && echo passed || echo "FAILED ($status)") in $((SECONDS - started)) s"
  [[ -n "$pulled" ]] && podman rmi -f "$image" >/dev/null
done
echo
for image in "${IMAGES[@]}"; do
  name="$(basename "$image" | tr ':' '-')"
  echo "$name: ${RESULTS[$name]}"
done
