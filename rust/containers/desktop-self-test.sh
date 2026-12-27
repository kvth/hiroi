#!/usr/bin/env bash
# Runs `hiroi --self-test` headless (weston's headless backend) in the desktop container. Its data
# stays in $HIROI_SELF_TEST_DIR between runs; $HIROI_SELF_TEST_DICTIONARY (a Yomitan zip) is
# mounted read-only and imported on the first run. ONNX Runtime, for OCR, is fetched into the
# repository's build/onnxruntime first (scripts/onnxruntime-linux.sh). Extra arguments go to podman
# run (e.g. -e PROFILE=debug, or dist: the packages' build).
#   HIROI_SELF_TEST_DICTIONARY=~/jitendex.zip rust/containers/desktop-self-test.sh
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
"$ROOT/scripts/onnxruntime-linux.sh"
# The C++ sources of the on-device translation (crates/hiroi-translation), kept between builds
SOURCES="${HIROI_NATIVE_SOURCES:-${XDG_CACHE_HOME:-$HOME/.cache}/hiroi/native-sources}"
mkdir -p "$SOURCES"
OUT="${HIROI_SELF_TEST_DIR:-${TMPDIR:-/tmp}/hiroi-self-test}"
mkdir -p "$OUT"
DICT=()
if [[ -n "${HIROI_SELF_TEST_DICTIONARY:-}" ]]; then
  DICT=(-v "$HIROI_SELF_TEST_DICTIONARY:/dictionary.zip:ro" -e HIROI_SELF_TEST_DICTIONARY=/dictionary.zip)
fi
exec podman run --rm -i --userns=keep-id --network=host \
  -v "$ROOT:/work" -v "$HOME/.cargo:/cargo" -v "$HOME/.rustup:/rustup" -v "$SOURCES:/native-sources" -v "$OUT:/scratch" "${DICT[@]}" \
  -e CARGO_HOME=/cargo -e RUSTUP_HOME=/rustup -e PATH=/cargo/bin:/usr/local/bin:/usr/bin:/bin \
  -e CARGO_TARGET_DIR=/work/rust/target-desktop -e HIROI_NATIVE_SOURCES=/native-sources -e HOME=/tmp "$@" \
  -w /work/rust hiroi-desktop-build bash -c '
  export XDG_RUNTIME_DIR=/tmp/xdg; mkdir -p -m 700 $XDG_RUNTIME_DIR
  weston --backend=headless-backend.so --socket=wayland-test --width=1920 --height=1080 --idle-time=0 >/tmp/weston.log 2>&1 &
  sleep 1
  WAYLAND_DISPLAY=wayland-test GTK_A11Y=none GSK_RENDERER=${GSK_RENDERER:-cairo} WEBKIT_DISABLE_DMABUF_RENDERER=1 dbus-run-session -- \
    target-desktop/${PROFILE:-release}/hiroi --self-test /scratch'
