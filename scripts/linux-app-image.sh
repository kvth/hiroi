# Sourced by scripts/install-linux.sh and scripts/package-linux.sh: builds Hiroi for Linux, the
# Rust app (rust/crates/hiroi-desktop), and lays out what's installed. The binary is built in the
# desktop build container (rust/containers/Containerfile.desktop: Debian 12, so it runs on the
# distributions since), with translation on the computer (Firefox's models and LFM2, whose models
# it downloads when they're wanted); the OCR models are the root build's (Gradle's :ocrModels,
# which downloads them once, checked against their SHA-256).
# Needs podman; a JDK 21 (JAVA_HOME, or /usr/lib/jvm/java-21-openjdk-amd64) only the first time,
# for the OCR models.

HIROI_VERSION="$(grep -m1 '^## ' "$REPO_ROOT/CHANGELOG.md" | cut -c4- | tr -d '[:space:]')"
HIROI_FEATURES=offline-translation,lfm2
HIROI_BIN="$REPO_ROOT/rust/target-desktop/release/hiroi"
OCR_MODELS="$REPO_ROOT/build/ocr-models/ocr"
ICON_SVG="$REPO_ROOT/rust/crates/hiroi-desktop/linux/io.github.kvth.hiroi.svg"
MENU_ENTRY="$REPO_ROOT/rust/crates/hiroi-desktop/linux/io.github.kvth.hiroi.desktop"
DESCRIPTION="Reads Japanese on the screen with OCR and looks its words up, with Anki"

# build_hiroi: the release binary ($HIROI_BIN; cargo builds what changed) and the OCR models
build_hiroi() {
  command -v podman >/dev/null || { echo "error: podman is needed to build Hiroi (rust/containers)" >&2; exit 1; }
  if ! podman image exists hiroi-desktop-build; then
    podman build -t hiroi-desktop-build -f "$REPO_ROOT/rust/containers/Containerfile.desktop" "$REPO_ROOT/rust/containers"
  fi
  "$REPO_ROOT/rust/containers/desktop.sh" cargo build --release --locked -p hiroi-desktop --features "$HIROI_FEATURES"
  if [[ ! -f "$OCR_MODELS/det.onnx" || ! -f "$OCR_MODELS/rec.onnx" || ! -f "$OCR_MODELS/characters.txt" ]]; then
    if [[ -z "${JAVA_HOME:-}" && -d /usr/lib/jvm/java-21-openjdk-amd64 ]]; then
      export JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64
    fi
    (cd "$REPO_ROOT" && ./gradlew --configure-on-demand --no-daemon -q :ocrModels)
  fi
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
# folder), the menu entry for LAUNCHER (PREFIX/bin/hiroi by default), the icons, the license
install_tree() {
  local root="$1" prefix="$2" launcher="${3:-$2/bin/hiroi}"
  local dir="$root$prefix"
  install -Dm755 "$HIROI_BIN" "$dir/bin/hiroi"
  install -d "$dir/share/hiroi/ocr" "$dir/share/applications" "$dir/share/icons/hicolor/scalable/apps" \
    "$dir/share/icons/hicolor/256x256/apps"
  install -m644 "$OCR_MODELS/det.onnx" "$OCR_MODELS/rec.onnx" "$OCR_MODELS/characters.txt" "$dir/share/hiroi/ocr/"
  menu_entry "$launcher" io.github.kvth.hiroi > "$dir/share/applications/io.github.kvth.hiroi.desktop"
  install -m644 "$ICON_SVG" "$dir/share/icons/hicolor/scalable/apps/io.github.kvth.hiroi.svg"
  icon_png 256 "$dir/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png"
  chmod 644 "$dir/share/applications/io.github.kvth.hiroi.desktop" "$dir/share/icons/hicolor/256x256/apps/io.github.kvth.hiroi.png"
  install -Dm644 "$REPO_ROOT/LICENSE" "$dir/share/licenses/hiroi/LICENSE"
}
