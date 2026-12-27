# Sourced by scripts/install-linux.sh and scripts/package-linux.sh: builds Hiroi for Linux, the
# Rust app (rust/crates/hiroi-desktop), and lays out what's installed. The binary is built in the
# desktop build container (rust/containers/Containerfile.desktop: Debian 12, so it runs on the
# distributions since), with translation on the computer: LFM2 with its model (230 MB, downloaded
# from Hugging Face once, checked against its SHA-256 and kept in ~/.cache/hiroi/lfm2), and Firefox's
# models, which Hiroi downloads when they're wanted; the OCR models are the root build's (Gradle's
# :ocrModels, which downloads them once, checked against their SHA-256), run by ONNX Runtime's
# library (scripts/onnxruntime-linux.sh: Microsoft's release, kept in ~/.cache/hiroi/onnxruntime).
# The binary is the `dist` profile's (fat LTO, stripped).
# Needs podman; a JDK 21 (JAVA_HOME, or /usr/lib/jvm/java-21-openjdk-amd64) only the first time,
# for the OCR models.

HIROI_VERSION="$(grep -m1 '^## ' "$REPO_ROOT/CHANGELOG.md" | cut -c4- | tr -d '[:space:]')"
HIROI_FEATURES=offline-translation,lfm2
HIROI_BIN="$REPO_ROOT/rust/target-desktop/dist/hiroi"
OCR_MODELS="$REPO_ROOT/build/ocr-models/ocr"
ONNXRUNTIME="$REPO_ROOT/build/onnxruntime"
ICON_SVG="$REPO_ROOT/rust/crates/hiroi-desktop/linux/io.github.kvth.hiroi.svg"
MENU_ENTRY="$REPO_ROOT/rust/crates/hiroi-desktop/linux/io.github.kvth.hiroi.desktop"
DESCRIPTION="Reads Japanese on the screen with OCR and looks its words up, with Anki"

# LFM2's model, where and what offline_translation.rs would download it as
lfm2_constant() {
  local value
  value="$(tr '\n' ' ' < "$REPO_ROOT/rust/crates/hiroi-desktop/src/offline_translation.rs" | grep -oP "const $1: &str =\s*\"\K[^\"]+")"
  [[ -n "$value" ]] || { echo "error: no $1 in offline_translation.rs" >&2; exit 1; }
  echo "$value"
}
LFM2_URL="$(lfm2_constant LFM2_URL)"
LFM2_SHA256="$(lfm2_constant LFM2_SHA256)"
LFM2_NAME="$(lfm2_constant LFM2_FILE)"
LFM2_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/hiroi/lfm2"
# Its license (LFM Open License v1.0), which goes with every copy of it
LFM2_LICENSE_SHA256=61d7e939a05911c765b7e98ffaa1ab5ca6c0174a65350766c25cb10197d19fc8

# fetch URL SHA256 FILE: FILE downloaded, unless it's there as it should be
fetch() {
  if [[ -f "$3" ]] && echo "$2  $3" | sha256sum -c --quiet 2>/dev/null; then return; fi
  echo "Downloading $(basename "$3")…"
  mkdir -p "$(dirname "$3")"
  curl -fsSL -o "$3.part" "$1"
  echo "$2  $3.part" | sha256sum -c --quiet || { echo "error: $1 isn't the file expected" >&2; rm -f "$3.part"; exit 1; }
  mv "$3.part" "$3"
}

# build_hiroi: the binary ($HIROI_BIN; cargo builds what changed), the OCR models, ONNX Runtime and LFM2's
build_hiroi() {
  command -v podman >/dev/null || { echo "error: podman is needed to build Hiroi (rust/containers)" >&2; exit 1; }
  if ! podman image exists hiroi-desktop-build; then
    podman build -t hiroi-desktop-build -f "$REPO_ROOT/rust/containers/Containerfile.desktop" "$REPO_ROOT/rust/containers"
  fi
  "$REPO_ROOT/rust/containers/desktop.sh" cargo build --profile dist --locked -p hiroi-desktop --features "$HIROI_FEATURES"
  "$REPO_ROOT/scripts/onnxruntime-linux.sh" "$ONNXRUNTIME"
  if [[ ! -f "$OCR_MODELS/det.onnx" || ! -f "$OCR_MODELS/rec.onnx" || ! -f "$OCR_MODELS/characters.txt" ]]; then
    if [[ -z "${JAVA_HOME:-}" && -d /usr/lib/jvm/java-21-openjdk-amd64 ]]; then
      export JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64
    fi
    (cd "$REPO_ROOT" && ./gradlew --configure-on-demand --no-daemon -q :ocrModels)
  fi
  fetch "$LFM2_URL" "$LFM2_SHA256" "$LFM2_CACHE/$LFM2_NAME"
  fetch "${LFM2_URL%/*}/LICENSE" "$LFM2_LICENSE_SHA256" "$LFM2_CACHE/LICENSE"
}

# menu_entry LAUNCHER ICON: Hiroi's menu entry for the launcher at LAUNCHER, with ICON
menu_entry() {
  sed -e "s|@BIN@|$1|g" -e "s|^Icon=.*|Icon=$2|" "$MENU_ENTRY"
}

# icon_png SIZE FILE: the icon as a PNG
icon_png() {
  if command -v rsvg-convert >/dev/null; then rsvg-convert -w "$1" -h "$1" "$ICON_SVG" -o "$2"
  elif command -v inkscape >/dev/null; then inkscape "$ICON_SVG" -w "$1" -h "$1" -o "$2" >/dev/null 2>&1
  else convert -background none -density 512 "$ICON_SVG" -resize "$1x$1" "$2"
  fi
}

# install_tree ROOT PREFIX [LAUNCHER]: Hiroi as installed under PREFIX, written into ROOT/PREFIX:
# bin/hiroi, share/hiroi/ocr (where the program finds its OCR models: ../share/hiroi/ocr from its
# folder), lib/hiroi/libonnxruntime.so (ONNX Runtime, found alike) with its license and notices in
# share/hiroi/onnxruntime, share/hiroi/lfm2 (LFM2's model and its license), the menu entry for
# LAUNCHER (PREFIX/bin/hiroi by default), the icons, the license
install_tree() {
  local root="$1" prefix="$2" launcher="${3:-$2/bin/hiroi}"
  local dir="$root$prefix"
  install -Dm755 "$HIROI_BIN" "$dir/bin/hiroi"
  install -d "$dir/share/hiroi/ocr" "$dir/share/hiroi/lfm2" "$dir/share/applications" "$dir/share/icons/hicolor/scalable/apps" \
    "$dir/share/icons/hicolor/256x256/apps"
  install -m644 "$OCR_MODELS/det.onnx" "$OCR_MODELS/rec.onnx" "$OCR_MODELS/characters.txt" "$dir/share/hiroi/ocr/"
  install -m644 "$LFM2_CACHE/$LFM2_NAME" "$LFM2_CACHE/LICENSE" "$dir/share/hiroi/lfm2/"
  install -Dm644 "$ONNXRUNTIME/libonnxruntime.so" "$dir/lib/hiroi/libonnxruntime.so"
  install -Dm644 -t "$dir/share/hiroi/onnxruntime" "$ONNXRUNTIME/LICENSE" "$ONNXRUNTIME/ThirdPartyNotices.txt"
  menu_entry "$launcher" io.github.kvth.hiroi > "$dir/share/applications/io.github.kvth.hiroi.desktop"
  install -m644 "$ICON_SVG" "$dir/share/icons/hicolor/scalable/apps/io.github.kvth.hiroi.svg"
  icon_png 256 "$dir/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png"
  chmod 644 "$dir/share/applications/io.github.kvth.hiroi.desktop" "$dir/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png"
  install -Dm644 "$REPO_ROOT/LICENSE" "$dir/share/licenses/hiroi/LICENSE"
}
