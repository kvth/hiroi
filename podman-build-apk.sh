#!/usr/bin/env bash
#
# Builds the Hiroi debug APK inside podman, so the Android SDK never touches
# the host system. See Containerfile.android.
#
# Usage:
#   podman-build-apk.sh [--install] [--no-lfm2] [--quick] [--tract] [--benchmark]
#     --install  also `adb install -r` the APK (needs adb on the host)
#     --quick    only the debug APK: no unit tests, release APK or test APK
#     --no-lfm2  leave LFM2 out of the APK, the better, slower translation on the phone:
#                its model (230 MB, downloaded once into Gradle's cache) and llama.cpp
#     --tract    OCR's models run by tract (in the Rust core) instead of ONNX Runtime, to compare
#                the two on a phone
#     --benchmark  a release APK the speed tests run in (rust/SPEED.md): all its code kept, and for
#                the emulator too
#
# The release APK is for phones (arm64) only, without the code nothing uses (R8); the debug APK also
# runs on the emulator (x86_64).
#
# Output, named after the version (CHANGELOG.md's newest heading): build/outputs/
# hiroi-<version>-debug.apk, hiroi-<version>-release.apk (not debuggable, signed with the
# same debug key, so either installs over the other), and hiroi-<version>-debug-androidTest.apk
# with the instrumented tests (scripts/emulator.sh ocr-test); "-no-lfm2" after the version
# without LFM2, "-tract" with tract, "-benchmark" with --benchmark. hiroi-debug.apk,
# hiroi-release.apk and hiroi-debug-androidTest.apk link to the newest. The release APKs with LFM2
# are kept for every version, the others only for this one.

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
cd "$REPO_ROOT"

INSTALL=false
LFM2=true
QUICK=false
OCR=onnxruntime
BENCHMARK=false
for arg in "$@"; do
  case "$arg" in
    --install) INSTALL=true ;;
    --no-lfm2) LFM2=false ;;
    --quick) QUICK=true ;;
    --tract) OCR=tract ;;
    --benchmark) BENCHMARK=true ;;
    *) echo "usage: $0 [--install] [--no-lfm2] [--quick] [--tract] [--benchmark]" >&2; exit 1 ;;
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
# This checkout's cargo target directory in the build's cache, apart from other checkouts' (Containerfile.android)
CARGO_TARGET_ID="$(printf '%s' "$REPO_ROOT" | sha256sum | cut -c1-16)"

# The version, as the app's build reads it: CHANGELOG.md's newest "## X.Y.Z"
VERSION="$(sed -n 's/^## \([0-9]*\.[0-9]*\.[0-9]*\)[[:space:]]*$/\1/p' "$REPO_ROOT/CHANGELOG.md" | head -1)"
if [ -z "$VERSION" ]; then
  echo "error: CHANGELOG.md has no version (## X.Y.Z)" >&2
  exit 1
fi
NAME="hiroi-$VERSION$($LFM2 || echo -no-lfm2)$([ "$OCR" != tract ] || echo -tract)$(! $BENCHMARK || echo -benchmark)"

echo "==> Building $VERSION's APKs inside podman (toolchain layers are cached after the first run), commit $GIT_COMMIT$($LFM2 || echo ", without LFM2")$($QUICK && echo ", only the debug APK")$([ "$OCR" != tract ] || echo ", OCR on tract")$(! $BENCHMARK || echo ", for the speed tests")"
# Exported apart first, as the names it exports are links to the last build's APKs
EXPORT_DIR="$(mktemp -d "$OUT_DIR/.export.XXXXXX")"
trap 'rm -rf "$EXPORT_DIR"' EXIT
# --ulimit nofile: RUN steps get a low open-files limit by default, which is
# too little for Gradle ("Too many open files" while configuring the build).
podman build \
  --ulimit nofile=65536:65536 \
  -f Containerfile.android \
  --target out \
  --build-arg GIT_COMMIT="$GIT_COMMIT" \
  --build-arg GIT_DATE="$GIT_DATE" \
  --build-arg LFM2="$LFM2" \
  --build-arg QUICK="$QUICK" \
  --build-arg OCR="$OCR" \
  --build-arg BENCHMARK="$BENCHMARK" \
  --build-arg CARGO_TARGET_ID="$CARGO_TARGET_ID" \
  -o type=local,dest="$EXPORT_DIR" \
  .

if [ ! -f "$EXPORT_DIR/hiroi-debug.apk" ]; then
  echo "==> Build finished but no APK was exported (hiroi-debug.apk)" >&2
  exit 1
fi
# Another version's debug and test APKs, and its release without LFM2, go: a build always
# replaced them. Release APKs with LFM2 stay, one for each version.
for old in "$OUT_DIR"/hiroi-*.apk; do
  base="$(basename "$old")"
  if [[ "$base" =~ ^hiroi-[0-9]+\.[0-9]+\.[0-9]+(-no-lfm2)?(-tract)?(-benchmark)?-(debug|debug-androidTest|release)\.apk$ ]] \
    && [[ "$base" != "hiroi-$VERSION"-* ]] \
    && ! [[ "$base" =~ ^hiroi-[0-9]+\.[0-9]+\.[0-9]+-release\.apk$ ]]; then
    rm -f "$old"
  fi
done
for kind in debug release debug-androidTest; do
  [ -f "$EXPORT_DIR/hiroi-$kind.apk" ] || continue
  mv -f "$EXPORT_DIR/hiroi-$kind.apk" "$OUT_DIR/$NAME-$kind.apk"
  # The unversioned name, for scripts/emulator.sh and --install: the newest build
  ln -sfn "$NAME-$kind.apk" "$OUT_DIR/hiroi-$kind.apk"
done

APK_PATH="$OUT_DIR/$NAME-debug.apk"
echo "==> APK ready: $APK_PATH"
[ -f "$OUT_DIR/$NAME-release.apk" ] && echo "==> Release APK: $OUT_DIR/$NAME-release.apk"

if $INSTALL; then
  adb install -r "$APK_PATH"
fi
