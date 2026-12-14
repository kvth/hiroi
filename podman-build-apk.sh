#!/usr/bin/env bash
#
# Builds the Hiroi debug APK inside podman, so the Android SDK never touches
# the host system. See Containerfile.android.
#
# Usage:
#   podman-build-apk.sh [--install] [--no-lfm2]
#     --install  also `adb install -r` the APK (needs adb on the host)
#     --no-lfm2  leave LFM2 out of the APK, the better, slower translation on the phone:
#                its model (230 MB, downloaded once into Gradle's cache) and llama.cpp
#
# Output: build/outputs/hiroi-debug.apk, hiroi-release.apk (not debuggable, signed
# with the same debug key, so either installs over the other), and
# hiroi-debug-androidTest.apk with the instrumented tests (scripts/emulator.sh ocr-test)

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$REPO_ROOT"

INSTALL=false
LFM2=true
for arg in "$@"; do
  case "$arg" in
    --install) INSTALL=true ;;
    --no-lfm2) LFM2=false ;;
    *) echo "usage: $0 [--install] [--no-lfm2]" >&2; exit 1 ;;
  esac
done

if ! command -v podman >/dev/null 2>&1; then
  echo "error: podman is not installed or not on PATH" >&2
  exit 1
fi

OUT_DIR="$REPO_ROOT/build/outputs"
mkdir -p "$OUT_DIR"

# The commit the APK is built from, for the About page: the build context has no .git, so it's
# worked out here. "-dirty" marks a build with changes that aren't committed.
GIT_COMMIT="$(git -C "$REPO_ROOT" rev-parse --short HEAD 2>/dev/null || echo unknown)"
if [ -n "$(git -C "$REPO_ROOT" status --porcelain 2>/dev/null)" ]; then
  GIT_COMMIT="$GIT_COMMIT-dirty"
fi
GIT_DATE="$(git -C "$REPO_ROOT" log -1 --format=%cs 2>/dev/null || true)"

echo "==> Building debug APK inside podman (toolchain layers are cached after the first run), commit $GIT_COMMIT$($LFM2 || echo ", without LFM2")"
# --ulimit nofile: RUN steps get a low open-files limit by default, which is
# too little for Gradle ("Too many open files" while configuring the build).
podman build \
  --ulimit nofile=65536:65536 \
  -f Containerfile.android \
  --target out \
  --build-arg GIT_COMMIT="$GIT_COMMIT" \
  --build-arg GIT_DATE="$GIT_DATE" \
  --build-arg LFM2="$LFM2" \
  -o type=local,dest="$OUT_DIR" \
  .

APK_PATH="$OUT_DIR/hiroi-debug.apk"
if [ ! -f "$APK_PATH" ]; then
  echo "==> Build finished but APK wasn't found at $APK_PATH" >&2
  exit 1
fi
echo "==> APK ready: $APK_PATH"
[ -f "$OUT_DIR/hiroi-release.apk" ] && echo "==> Release APK: $OUT_DIR/hiroi-release.apk"

if $INSTALL; then
  adb install -r "$APK_PATH"
fi
