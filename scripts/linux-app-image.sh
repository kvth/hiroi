# Sourced by scripts/install-linux.sh and scripts/package-linux.sh: builds Hiroi for Linux with
# its own Java runtime (jpackage) as an app image, the folder each installs or packages.
# Needs a JDK 21 (JAVA_HOME, or /usr/lib/jvm/java-21-openjdk-amd64) with jpackage.

if [[ -z "${JAVA_HOME:-}" && -d /usr/lib/jvm/java-21-openjdk-amd64 ]]; then
  export JAVA_HOME=/usr/lib/jvm/java-21-openjdk-amd64
fi
JPACKAGE="${JAVA_HOME:+$JAVA_HOME/bin/}jpackage"
command -v "$JPACKAGE" >/dev/null || { echo "error: jpackage not found: install a JDK 21 and set JAVA_HOME" >&2; exit 1; }

# What jdeps finds the jars need, with HTTPS's crypto and the charsets
JLINK_MODULES=java.base,java.desktop,java.logging,java.net.http,java.scripting,java.sql,java.xml,jdk.charsets,jdk.crypto.ec,jdk.jfr,jdk.jsobject,jdk.localedata,jdk.net,jdk.security.auth,jdk.unsupported,jdk.unsupported.desktop,jdk.xml.dom,jdk.zipfs

# Options the launcher starts Java with: sun.nio.ch for KWin's screenshots, hiroi.home for the shortcut's command
JAVA_OPTIONS='-Xmx2g --enable-native-access=ALL-UNNAMED --add-opens=java.base/sun.nio.ch=ALL-UNNAMED -Dhiroi.home=$APPDIR/..'

HIROI_VERSION="$(grep -m1 '^## ' "$REPO_ROOT/CHANGELOG.md" | cut -c4- | tr -d '[:space:]')"

# build_app_image DEST: builds the jars and writes the app image to DEST/hiroi
build_app_image() {
  (cd "$REPO_ROOT" && ./gradlew --configure-on-demand -q :desktop:installDist)
  "$JPACKAGE" --type app-image --name hiroi --dest "$1" --app-version "$HIROI_VERSION" \
    --input "$REPO_ROOT/desktop/build/install/hiroi/lib" --main-jar desktop.jar \
    --main-class io.github.kvth.hiroi.desktop.MainKt \
    --java-options "$JAVA_OPTIONS" \
    --add-modules "$JLINK_MODULES" --jlink-options '--strip-debug --no-man-pages --no-header-files'
}

# menu_entry LAUNCHER ICON: Hiroi's menu entry for the launcher at LAUNCHER, with ICON
menu_entry() {
  sed -e "s|@BIN@|$1|g" -e "s|^Icon=.*|Icon=$2|" "$REPO_ROOT/desktop/linux/io.github.kvth.hiroi.desktop"
}
