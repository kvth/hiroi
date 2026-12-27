#!/usr/bin/env bash
#
# Runs Hiroi in an Android 15 emulator inside podman, set up like a phone in
# use: Japanese system language, the accessibility service on, Hiroi as the
# digital assistant and a dictionary imported. Needs /dev/kvm. The emulator
# image is the `emulator` stage of Containerfile.android.
#
# Usage: scripts/emulator.sh <command>
#   start [--fresh] [dictionary.zip | folder]...
#                            boot and set everything up, with these dictionaries (a folder's zips in
#                            the order of their names); the default is scripts/example-dictionary.zip
#                            (scripts/make-example-dictionary.py). The dictionaries are imported on
#                            this computer, as the app would (the Rust core's import_dictionaries
#                            example, needs cargo), kept in ~/.cache/hiroi/emulator-dictionaries for
#                            the next start
#                            and copied onto the emulator. The first start saves a snapshot of the
#                            phone set up, and later ones start from it in seconds, installing the
#                            APK when it's another (data kept). Other dictionaries, or a change to
#                            Hiroi's dictionary code, copy the dictionaries again and save the
#                            snapshot anew; a new emulator, renderer or --fresh sets it all up again.
#                            The renderer is the NVIDIA GPU when podman can hand it to the emulator
#                            (the NVIDIA Container Toolkit's CDI spec), the driver works and a
#                            throwaway emulator rendered with it (tried once per driver version),
#                            else software; EMULATOR_GPU=host|swiftshader_indirect|swangle_indirect picks one
#   view                     open a window showing the emulator that you can click and type in
#                            (closing it leaves the emulator running)
#   install                  reinstall build/outputs/hiroi-debug.apk, keeping app data
#   ocr-test                 install both APKs and run the instrumented OCR test on the saved
#                            screens in testdata/captures (SavedScreenOcrTest)
#   import <dictionary.zip>  import another Yomitan dictionary in the app (slow for big ones)
#   anki [deck.apkg]         install AnkiDroid and AnkiConnect Android, import a deck (default: the
#                            Lapis note type) and start AnkiConnect on the emulator's 127.0.0.1:8765
#   yomitan <settings.json>  hand a Yomitan settings export to Hiroi to take a card format from
#   fake-anki                serve a small fake AnkiConnect deck on the emulator's 127.0.0.1:8765,
#                            where Hiroi looks by default (scripts/fake-ankiconnect.py); then pick
#                            the deck Japanese::Core and the field Word in Hiroi's Anki section;
#                            with FAKE_ANKI_DELAY=<seconds>, its duplicate check takes that long
#   settings                 open the Settings app (Japanese text to try Hiroi on)
#   app                      open Hiroi at its example sentences (Help → Try it)
#   trigger                  open the Hiroi overlay on the current screen, as long-pressing power does
#   tap <x> <y>              tap at screen pixels (the screen is 1080x2400)
#   texts                    list the text on screen with the position to tap it. Run it
#                            before trigger: Hiroi's boxes sit exactly there. With the
#                            overlay open it lists the panel's text and buttons
#   screenshot [file.png]    save a screenshot (default build/emulator/screenshot.png)
#   logcat                   Hiroi's log lines and crashes
#   adb <args...>            run any adb command in the emulator
#   stop                     shut the emulator down (the snapshot stays, in the podman volume
#                            hiroi-emulator-state; podman volume rm it to free its few GB)
#
# Typical round: start, settings, texts (find a box), trigger, tap X Y (the box),
# texts (find the panel), tap X Y (a word in it), screenshot.
# After a code change: ./podman-build-apk.sh --no-lfm2 && scripts/emulator.sh install
# (with LFM2 the APK is nearly three times as big (380 MB) and takes that much longer to install)

set -euo pipefail

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

CONTAINER=hiroi-emulator
ANKIDROID_VERSION=2.25.3
ANKICONNECT_VERSION=1.15
LAPIS_VERSION=1.7.0
VIEWER=hiroi-emulator-view
# The AVD, its snapshot and adb's key (the snapshot's phone only lets that key in), kept between starts
VOLUME="$CONTAINER-state"
SNAPSHOT=ready
# A snapshot only loads with the memory it was saved with
MEMORY=2048
# The data partition in MB; the AVD's own 800 MB doesn't hold many dictionaries. It only grows
# when the phone is set up from scratch.
DATA_SIZE=6144
# The renderer without the GPU
SOFTWARE_GPU=swiftshader_indirect
IMAGE=localhost/hiroi-emulator
PACKAGE=io.github.kvth.hiroi
APK=build/outputs/hiroi-debug.apk
OUT=build/emulator
# Dictionaries imported on this computer, by what they were made from (dictionaries_key)
DICTIONARY_CACHE="${XDG_CACHE_HOME:-$HOME/.cache}/hiroi/emulator-dictionaries"
# Whether the GPU worked in the emulator, with which NVIDIA driver: "<version> works|failed"
GPU_CHECKED="${XDG_CACHE_HOME:-$HOME/.cache}/hiroi/emulator-gpu"
# On the phone, the sha256 of the APK installed last
APK_SUM=/data/local/tmp/hiroi-apk.sha256

die() { echo "error: $*" >&2; exit 1; }

adb() { podman exec "$CONTAINER" adb "$@"; }

# Copies file $1 to $2 in the container (podman cp takes [ ] in names, as dictionaries have, for a pattern)
copy_in() {
  podman exec -i "$CONTAINER" sh -c 'cat > "$1"' sh "$2" < "$1"
}

require_running() {
  [ "$(podman inspect -f '{{.State.Running}}' "$CONTAINER" 2>/dev/null)" = true ] ||
    die "the emulator isn't running; start it with: $0 start"
}

# Sets GPU to the renderer to use: EMULATOR_GPU, else the NVIDIA GPU (host) when its driver
# works, podman can hand it to containers (a CDI spec from the NVIDIA Container Toolkit) and the
# emulator renders with it (gpu_works); else software.
choose_gpu() {
  GPU=${EMULATOR_GPU:-$SOFTWARE_GPU}
  [ -z "${EMULATOR_GPU:-}" ] && command -v nvidia-smi >/dev/null || return 0
  GPU_DRIVER=$(nvidia-smi --query-gpu=driver_version --format=csv,noheader 2>/dev/null | head -1) || GPU_DRIVER=""
  if [ -z "$GPU_DRIVER" ]; then
    echo "    (rendering in software: nvidia-smi fails; after a driver update, reboot)"
  elif ! grep -qs 'nvidia.com/gpu' /etc/cdi/* /var/run/cdi/*; then
    echo "    (rendering in software: podman can't hand the GPU to the emulator; install the NVIDIA Container"
    echo "    Toolkit and run: sudo nvidia-ctk cdi generate --output=/etc/cdi/nvidia.yaml)"
  elif gpu_works; then
    GPU=host
  else
    echo "    (rendering in software: the emulator didn't render with the GPU and driver $GPU_DRIVER;"
    echo "    rm $GPU_CHECKED to try again)"
  fi
}

# Whether the emulator renders with the GPU and driver $GPU_DRIVER. The first time, a throwaway
# emulator from the image tries (about a minute), so the snapshot isn't set up anew for a GPU that
# doesn't work; the answer is kept in $GPU_CHECKED until the driver changes.
gpu_works() {
  local name="$CONTAINER-gpu-check" result=failed
  if [ "$(cut -d' ' -f1 "$GPU_CHECKED" 2>/dev/null)" != "$GPU_DRIVER" ]; then
    echo "==> Trying the GPU (driver $GPU_DRIVER) in a throwaway emulator"
    podman rm -f "$name" >/dev/null 2>&1 || true
    if podman run -d --name "$name" --device /dev/kvm --device nvidia.com/gpu=all -e NVIDIA_DRIVER_CAPABILITIES=all \
      "$IMAGE" emulator -avd test -no-window -no-audio -no-boot-anim -no-snapshot -gpu host -memory "$MEMORY" >/dev/null; then
      for _ in $(seq 1 90); do
        if [ "$(podman exec "$name" adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ]; then
          podman exec "$name" adb shell dumpsys SurfaceFlinger | grep -qi 'GLES: .*nvidia' && result=works
          break
        fi
        # Without the GPU's renderer the emulator keeps running, but never boots
        [ "$(podman inspect -f '{{.State.Running}}' "$name" 2>/dev/null)" = true ] || break
        podman logs "$name" 2>&1 | grep -q 'Could not start renderer' && break
        sleep 2
      done
      [ $result = works ] || podman logs --tail 5 "$name" 2>&1 | sed 's/^/    /'
    fi
    podman rm -f "$name" >/dev/null 2>&1 || true
    mkdir -p "$(dirname "$GPU_CHECKED")"
    echo "$GPU_DRIVER $result" > "$GPU_CHECKED"
  fi
  [ "$(cut -d' ' -f2 "$GPU_CHECKED")" = works ]
}

# What the GPU renders with on the phone, e.g. "GLES: Google (NVIDIA Corporation), Android
# Emulator OpenGL ES Translator (NVIDIA GeForce …)"
renderer() {
  adb shell dumpsys SurfaceFlinger 2>/dev/null | grep -m1 -o 'GLES: .*' | tr -d '\r' || true
}

# Stops when there's too little memory for another emulator: with the host short of memory,
# QEMU hung. EMULATOR_LOW_MEMORY=1 starts anyway.
check_memory() {
  local available others
  available=$(awk '/^MemAvailable:/ { print int($2 / 1024) }' /proc/meminfo)
  if [ "$available" -ge $((MEMORY + 2000)) ] || [ -n "${EMULATOR_LOW_MEMORY:-}" ]; then
    return
  fi
  others=$(podman ps --filter "ancestor=$IMAGE" --format '{{.Names}}' | paste -sd' ')
  die "only $available MB of memory available, and the emulator takes about $((MEMORY + 2000)); running: ${others:-no other emulator}. Stop one, or start anyway with EMULATOR_LOW_MEMORY=1"
}

# Imports dictionaries on this computer with the Rust core's importer
# (rust/crates/hiroi-core/examples/import_dictionaries.rs): <out> <dictionary.zip>...
import_dictionaries() {
  command -v cargo >/dev/null || die "no cargo to import the dictionaries with (rustup.rs)"
  (cd "$REPO_ROOT/rust" && cargo run --release -q -p hiroi-core --example import_dictionaries -- "$@")
}

# The dictionaries to start with, a path a line: zips, and folders' zips in the order of their names.
dictionary_list() {
  local given
  for given in "$@"; do
    if [ -d "$given" ]; then
      find "$(realpath "$given")" -maxdepth 1 -name '*.zip' | LC_ALL=C sort
    elif [ -f "$given" ]; then
      realpath "$given"
    else
      die "$given not found"
    fi
  done
}

# What dictionaries imported from the zips in list file $1 depend on: the zips and the code that
# writes Hiroi's dictionary files.
dictionaries_key() {
  {
    while IFS= read -r zip; do stat -c '%n %s %Y' "$zip"; done < "$1"
    find "$REPO_ROOT"/rust/crates/hiroi-dictionary/src/dictionary "$REPO_ROOT"/rust/crates/hiroi-base/src/dictionary \
      "$REPO_ROOT"/rust/crates/hiroi-base/src/japanese "$REPO_ROOT"/rust/crates/hiroi-core/examples/import_dictionaries.rs \
      -name '*.rs' | LC_ALL=C sort | xargs cat
  } | sha256sum | cut -c1-16
}

# Imports the zips in list file $1 on this computer, unless that's cached already, and sets
# DICTIONARIES to the folder with the files for Hiroi's files folder. Keeps the two used last,
# and those used in the last hour (by other starts, maybe).
prepare_dictionaries() {
  local key dir tmp
  key=$(dictionaries_key "$1")
  dir="$DICTIONARY_CACHE/$key"
  if [ ! -d "$dir" ]; then
    echo "==> Importing $(wc -l < "$1") dictionaries on this computer (for the next starts too, until Hiroi's dictionary code changes)"
    mkdir -p "$DICTIONARY_CACHE"
    tmp=$(mktemp -d "$DICTIONARY_CACHE/importing-XXXXXX")
    local zips
    mapfile -t zips < "$1"
    if ! import_dictionaries "$tmp/files" "${zips[@]}"; then
      rm -rf "$tmp"
      die "importing the dictionaries failed"
    fi
    cp "$1" "$tmp/list"
    # Another start may have imported them meanwhile
    mv -T "$tmp" "$dir" 2>/dev/null || rm -rf "$tmp"
  fi
  touch "$dir"
  find "$DICTIONARY_CACHE" -mindepth 1 -maxdepth 1 -type d ! -name 'importing-*' -printf '%T@ %p\n' |
    sort -rn | tail -n +3 | awk -v before="$(($(date +%s) - 3600))" '$1 < before' | cut -d' ' -f2- |
    xargs -r -d '\n' rm -rf
  DICTIONARIES=$dir
}

# Puts the dictionaries in $DICTIONARIES into Hiroi's files folder, in place of those it has.
push_dictionaries() {
  local count expected
  echo "==> Copying the dictionaries onto the emulator ($(du -sh "$DICTIONARIES/files" | cut -f1))"
  adb shell am force-stop "$PACKAGE"
  # files/ is only there once Hiroi has run
  adb shell run-as "$PACKAGE" sh -c "'rm -rf files/dictionaries files/dictionaries.json; mkdir -p files'"
  # Private, as the app's own files are
  tar -C "$DICTIONARIES/files" --mode=go= -c . | podman exec -i "$CONTAINER" adb exec-in run-as "$PACKAGE" tar -x -C files
  count=$(adb shell run-as "$PACKAGE" ls files/dictionaries | grep -c '\.hd$' || true)
  expected=$(find "$DICTIONARIES/files/dictionaries" -name '*.hd' | wc -l)
  [ "$count" = "$expected" ] || die "only $count of the $expected dictionary files reached the emulator"
}

# Saves the phone as it is as the snapshot later starts take: the phone set up as $1 says
# (phone_key), with the dictionaries of $DICTIONARIES.
save_snapshot() {
  echo "==> Saving a snapshot for the next start"
  if adb emu avd snapshot save "$SNAPSHOT" | grep -q '^OK'; then
    podman exec "$CONTAINER" sh -c "printf '%s\n%s\n' '$1' '$(basename "$DICTIONARIES")' > /root/.android/hiroi-snapshot"
  else
    echo "warning: the snapshot wasn't saved; the next start sets everything up again" >&2
  fi
}

# The viewer shares the emulator's network, so it has to go first. The emulator is shut down
# rather than killed, so its disk images in the volume stay whole.
remove_containers() {
  podman rm -f "$VIEWER" >/dev/null 2>&1 || true
  if [ "$(podman inspect -f '{{.State.Running}}' "$CONTAINER" 2>/dev/null)" = true ]; then
    adb emu kill >/dev/null 2>&1 || true
    podman stop -t 30 "$CONTAINER" >/dev/null 2>&1 || true
  fi
  podman rm -f "$CONTAINER" >/dev/null 2>&1 || true
}

# Starts the emulator with the given snapshot options. Lock files left by an emulator that was
# killed would keep it from opening the AVD. With the GPU, podman hands it over by its CDI spec.
run_emulator() {
  local gpu=()
  [ "$GPU" = host ] && gpu=(--device nvidia.com/gpu=all -e NVIDIA_DRIVER_CAPABILITIES=all)
  podman run -d --name "$CONTAINER" --device /dev/kvm "${gpu[@]}" -v "$VOLUME:/root/.android" \
    -v "$REPO_ROOT/build/outputs:/apk:ro,Z" "$IMAGE" \
    sh -c 'rm -rf /root/.android/avd/test.avd/*.lock; exec emulator "$@"' sh \
    -avd test -no-window -no-audio -no-boot-anim -gpu "$GPU" -memory "$MEMORY" -partition-size "$DATA_SIZE" \
    -no-snapshot-save "$@" >/dev/null
}

# What a snapshot depends on besides the dictionaries: the emulator and system image (their
# versions and the AVD, not the image's id, which changes with the toolchain), the renderer, the
# memory and the data partition.
phone_key() {
  podman run --rm "$IMAGE" sh -c 'cd "$ANDROID_SDK_ROOT"; cat emulator/source.properties system-images/*/*/*/source.properties /root/.android/avd/test.avd/config.ini' |
    sha256sum | cut -c1-16 | sed "s/\$/ gpu=$GPU memory=$MEMORY data=$DATA_SIZE/"
}

# What the saved snapshot was made from (empty without one): the phone_key, and on a second line
# the dictionaries'.
snapshot_key() {
  podman volume exists "$VOLUME" || return 0
  podman run --rm -v "$VOLUME:/root/.android" "$IMAGE" cat /root/.android/hiroi-snapshot 2>/dev/null || true
}

wait_for_boot() {
  for _ in $(seq 1 150); do
    [ "$(adb shell getprop sys.boot_completed 2>/dev/null | tr -d '\r')" = 1 ] && return
    # Gone, e.g. as the GPU didn't work
    [ "$(podman inspect -f '{{.State.Running}}' "$CONTAINER" 2>/dev/null)" = true ] || return 1
    sleep 2
  done
  return 1
}

cmd_install() {
  require_running
  [ -f "$APK" ] || die "no APK yet; build it with ./podman-build-apk.sh"
  adb install -r "/apk/$(basename "$APK")" | tail -1
  adb shell "echo $(sha256sum < "$APK" | cut -c1-64) > $APK_SUM"
}

# Installs the APK unless the phone has it already
install_if_new() {
  if [ "$(adb shell cat "$APK_SUM" 2>/dev/null | tr -d '\r')" = "$(sha256sum < "$APK" | cut -c1-64)" ]; then
    echo "==> Hiroi is installed already (this APK)"
    return
  fi
  echo "==> Installing Hiroi"
  cmd_install
}

# Turns Hiroi's accessibility service on (again: force-stopping the app turns it off) and makes
# Hiroi the digital assistant.
enable_hiroi() {
  adb shell settings put secure enabled_accessibility_services "$PACKAGE/$PACKAGE.HiroiAccessibilityService"
  adb shell settings put secure accessibility_enabled 1
  adb shell cmd role add-role-holder android.app.role.ASSISTANT "$PACKAGE" 0
  for _ in $(seq 1 10); do
    adb shell dumpsys accessibility | grep -qE "label=Hiroi.* screen text" && return
    sleep 1
  done
  echo "warning: the accessibility service didn't start; captures fall back to the assist data" >&2
}

cmd_ocr_test() {
  require_running
  local tests=build/outputs/hiroi-debug-androidTest.apk
  [ -f "$APK" ] && [ -f "$tests" ] || die "no APKs yet; build them with ./podman-build-apk.sh"
  cmd_install
  adb install -r "/apk/$(basename "$tests")" | tail -1
  adb shell am instrument -w -e class "$PACKAGE.SavedScreenOcrTest" "$PACKAGE.test/androidx.test.runner.AndroidJUnitRunner"
}

cmd_import() {
  require_running
  local zip="${1:?usage: $0 import <dictionary.zip>}" name
  [ -f "$zip" ] || die "$zip not found"
  name="import-$(date +%s).zip"
  # Into the app's own cache, then "open" it with Hiroi; debug builds accept file:// URIs there.
  copy_in "$zip" "/tmp/$name"
  adb push "/tmp/$name" "/data/local/tmp/$name" >/dev/null 2>&1
  adb shell run-as "$PACKAGE" cp "/data/local/tmp/$name" "cache/$name"
  adb shell rm "/data/local/tmp/$name"
  adb logcat -c
  adb shell am start -a android.intent.action.VIEW -t application/zip \
    -d "file:///data/user/0/$PACKAGE/cache/$name" -n "$PACKAGE/.MainActivity" >/dev/null 2>&1
  echo "==> Importing $(basename "$zip") (big dictionaries take a few minutes)"
  local line=""
  for _ in $(seq 1 900); do
    line="$(adb logcat -d -s HiroiImport:I | grep -E 'Imported|Import failed|Not imported yet' | tail -1 || true)"
    [ -n "$line" ] && break
    sleep 1
  done
  adb shell run-as "$PACKAGE" rm -f "cache/$name"
  [ -n "$line" ] || die "no result from the import after 15 minutes"
  echo "${line#*: }"
  [[ "$line" == *Imported* ]] || exit 1
}

cmd_start() {
  [ -r /dev/kvm ] && [ -w /dev/kvm ] || die "/dev/kvm is not accessible"
  local fresh=false
  [ "${1:-}" = --fresh ] && { fresh=true; shift; }
  [ $# -gt 0 ] || set -- scripts/example-dictionary.zip
  [ -f "$APK" ] || ./podman-build-apk.sh --no-lfm2
  local list
  list=$(mktemp)
  dictionary_list "$@" > "$list"
  [ -s "$list" ] || die "no dictionaries in $*"
  prepare_dictionaries "$list"
  rm -f "$list"

  echo "==> Building the emulator image (cached after the first run)"
  podman build --ulimit nofile=65536:65536 -f Containerfile.android --target emulator -t "$IMAGE" . >/dev/null

  remove_containers
  check_memory
  choose_gpu
  local phone saved
  phone=$(phone_key)
  saved=$(snapshot_key)
  if ! $fresh && [ "$(sed -n 1p <<< "$saved")" = "$phone" ]; then
    echo "==> Booting Android from its snapshot"
    run_emulator -snapshot "$SNAPSHOT"
    wait_for_boot || die "the emulator did not finish booting"
    install_if_new
    if [ "$(sed -n 2p <<< "$saved")" != "$(basename "$DICTIONARIES")" ]; then
      push_dictionaries
      enable_hiroi
      adb shell input keyevent KEYCODE_HOME
      save_snapshot "$phone"
    fi
    adb shell input keyevent KEYCODE_HOME
    echo "==> Ready. Watch and click along with: $0 view"
    return
  fi

  echo "==> Booting Android (set up from scratch; later starts take a snapshot of it)"
  podman volume rm -f "$VOLUME" >/dev/null 2>&1 || true
  run_emulator -no-snapshot-load
  wait_for_boot || die "the emulator did not finish booting"
  [ "$GPU" = host ] && echo "    ($(renderer))"

  echo "==> Switching to Japanese"
  adb root >/dev/null
  sleep 2
  adb wait-for-device
  adb shell setprop persist.sys.locale ja-JP
  # Restart the Android framework so the locale applies; system_server sets boot_completed again.
  adb shell setprop sys.boot_completed 0
  adb shell setprop ctl.restart zygote
  wait_for_boot || die "Android did not come back after switching to Japanese"

  echo "==> Installing Hiroi"
  cmd_install
  push_dictionaries
  enable_hiroi
  adb shell input keyevent KEYCODE_HOME
  save_snapshot "$phone"
  echo "==> Ready. Watch and click along with: $0 view"
}

# Taps the first text on screen matching a regular expression, optionally only right of x=$2 and
# above y=$3. Retries for $4 seconds (default 15) while the screen appears.
tap_text() {
  local pattern=$1 min_x=${2:-0} max_y=${3:-99999} tries=${4:-15} position
  for _ in $(seq 1 "$tries"); do
    position=$(cmd_texts 2>/dev/null | awk -v p="$pattern" -v x="$min_x" -v y="$max_y" '$1 >= x && $2 <= y && $0 ~ p { print $1, $2; exit }')
    if [ -n "$position" ]; then
      adb shell input tap $position
      return 0
    fi
    sleep 1
  done
  return 1
}

# Waits until a text matching the regular expression is on screen.
wait_for_text() {
  for _ in $(seq 1 "${2:-30}"); do
    cmd_texts 2>/dev/null | grep -qE "$1" && return 0
    sleep 1
  done
  return 1
}

cmd_anki() {
  require_running
  local deck="${1:-}" downloads="$OUT/downloads"
  mkdir -p "$downloads"
  fetch() {
    local file="$downloads/$(basename "$1")"
    [ -f "$file" ] || curl -fsSL -o "$file" "$1"
    echo "$file"
  }
  local ankidroid ankiconnect
  ankidroid=$(fetch "https://github.com/ankidroid/Anki-Android/releases/download/v$ANKIDROID_VERSION/variant-abi-AnkiDroid-$ANKIDROID_VERSION-x86_64.apk")
  ankiconnect=$(fetch "https://github.com/KamWithK/AnkiconnectAndroid/releases/download/$ANKICONNECT_VERSION/ankiconnect_android_${ANKICONNECT_VERSION//./_}.apk")
  [ -n "$deck" ] || deck=$(fetch "https://github.com/donkuri/lapis/releases/download/$LAPIS_VERSION/Lapis.apkg")
  [ -f "$deck" ] || die "$deck not found"

  echo "==> Installing AnkiDroid $ANKIDROID_VERSION and AnkiConnect Android $ANKICONNECT_VERSION"
  for apk in "$ankidroid" "$ankiconnect"; do
    podman cp "$apk" "$CONTAINER:/tmp/$(basename "$apk")"
    adb install -r "/tmp/$(basename "$apk")" | tail -1
  done
  adb shell pm grant com.ichi2.anki android.permission.POST_NOTIFICATIONS
  adb shell appops set com.ichi2.anki MANAGE_EXTERNAL_STORAGE allow
  adb shell pm grant com.kamwithk.ankiconnectandroid android.permission.POST_NOTIFICATIONS
  adb shell pm grant com.kamwithk.ankiconnectandroid com.ichi2.anki.permission.READ_WRITE_DATABASE
  # The fake server's port forwarding would keep AnkiConnect from listening on 8765.
  podman exec "$CONTAINER" pkill -f fake-ankiconnect.py >/dev/null 2>&1 || true
  adb reverse --remove tcp:8765 >/dev/null 2>&1 || true

  echo "==> Setting up AnkiDroid"
  adb shell monkey -p com.ichi2.anki -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
  tap_text "Get started" 0 99999 8 || true # only on the very first start
  wait_for_text "AnkiDroid" || die "AnkiDroid didn't open"

  local name
  name=$(basename "$deck")
  echo "==> Importing $name"
  copy_in "$deck" "/tmp/$name"
  adb push "/tmp/$name" "/sdcard/Download/$name" >/dev/null 2>&1
  adb shell am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d "file:///sdcard/Download/$name" >/dev/null
  sleep 2
  # AnkiDroid can't open a plain file path, but takes the file from the media store.
  local id
  id=$(adb shell content query --uri content://media/external/file --projection _id --where "_display_name=\'$name\'" |
    grep -o "_id=[0-9]*" | tail -1 | cut -d= -f2)
  [ -n "$id" ] || die "$name isn't in the media store"
  adb shell am start -a android.intent.action.VIEW -d "content://media/external/file/$id" -t application/apkg com.ichi2.anki >/dev/null
  tap_text "^ *[0-9]+ +[0-9]+ +(追加|Add)$" 600 1800 || die "AnkiDroid didn't offer to import $name"
  tap_text "(インポート|Import)$" 800 || die "AnkiDroid's import screen didn't open"
  wait_for_text "概要|Summary" 60 || die "the import didn't finish"
  adb shell input keyevent KEYCODE_BACK

  # Hiroi's "Open in Anki" link only searches the card browser's last deck: make that all decks.
  adb shell am start -a android.intent.action.VIEW -d "anki://x-callback-url/browser" com.ichi2.anki >/dev/null
  tap_text "(デフォルト|Default)$" 0 400 || die "AnkiDroid's card browser didn't open"
  tap_text "(すべてのデッキ|All decks)$" || die "no deck list in the card browser"
  adb shell input keyevent KEYCODE_HOME

  echo "==> Starting AnkiConnect Android"
  adb shell monkey -p com.kamwithk.ankiconnectandroid -c android.intent.category.LAUNCHER 1 >/dev/null 2>&1
  tap_text "START SERVICE" || die "AnkiConnect Android didn't open"
  sleep 2
  adb forward tcp:18765 tcp:8765 >/dev/null
  podman exec "$CONTAINER" python3 -c '
import json, urllib.request
def anki(action, **params):
    request = urllib.request.Request("http://127.0.0.1:18765", data=json.dumps({"action": action, "version": 6, "params": params}).encode())
    return json.loads(urllib.request.urlopen(request, timeout=20).read())["result"]
print("    decks:", ", ".join(anki("deckNames")))
print("    note types:", ", ".join(anki("modelNames")))
' || die "AnkiConnect Android doesn't answer"
  adb shell input keyevent KEYCODE_HOME
  echo "==> Anki is ready on the emulator's 127.0.0.1:8765, where Hiroi looks by default"
}

cmd_yomitan() {
  require_running
  local settings="${1:?usage: $0 yomitan <yomitan-settings.json>}" name
  [ -f "$settings" ] || die "$settings not found"
  name="yomitan-settings-$(date +%s).json"
  copy_in "$settings" "/tmp/$name"
  adb push "/tmp/$name" "/data/local/tmp/$name" >/dev/null 2>&1
  adb shell run-as "$PACKAGE" cp "/data/local/tmp/$name" "cache/$name"
  adb shell rm "/data/local/tmp/$name"
  adb shell am start -a android.intent.action.VIEW -t application/json \
    -d "file:///data/user/0/$PACKAGE/cache/$name" -n "$PACKAGE/.MainActivity" >/dev/null 2>&1
  echo "==> Hiroi has the settings; pick the card format in its dialog (texts, then tap)"
}

cmd_fake_anki() {
  require_running
  podman cp scripts/fake-ankiconnect.py "$CONTAINER:/tmp/fake-ankiconnect.py"
  podman exec "$CONTAINER" pkill -f fake-ankiconnect.py >/dev/null 2>&1 || true
  podman exec -d -e FAKE_ANKI_DELAY="${FAKE_ANKI_DELAY:-0}" "$CONTAINER" python3 /tmp/fake-ankiconnect.py >/dev/null
  # The phone's 127.0.0.1:8765 then reaches the fake server in the container.
  adb reverse tcp:8765 tcp:8765 >/dev/null
  echo "==> Fake AnkiConnect on the emulator's 127.0.0.1:8765 (deck Japanese::Core, field Word)"
}

cmd_view() {
  require_running
  [ -n "${DISPLAY:-}" ] || die "no X display (DISPLAY is not set)"
  local xauth=()
  [ -n "${XAUTHORITY:-}" ] && xauth=(-v "$XAUTHORITY:/tmp/.Xauthority:ro" -e XAUTHORITY=/tmp/.Xauthority)
  podman rm -f "$VIEWER" >/dev/null 2>&1 || true
  # Shares the emulator container's network, so scrcpy reaches its adb server on localhost.
  podman run -d --name "$VIEWER" --network "container:$CONTAINER" \
    -e DISPLAY="$DISPLAY" -v /tmp/.X11-unix:/tmp/.X11-unix "${xauth[@]}" \
    -e ADB=/opt/android-sdk/platform-tools/adb \
    "$IMAGE" scrcpy --render-driver=software --no-audio --window-title "Hiroi emulator" >/dev/null
  echo "==> Opened the emulator window. Open Hiroi with the accessibility button floating at the right"
  echo "    edge; back: right click, home: middle click, more shortcuts: https://github.com/Genymobile/scrcpy/blob/master/doc/shortcuts.md"
}

cmd_app() {
  require_running
  adb shell am start -n "$PACKAGE/.MainActivity" --es page try >/dev/null 2>&1
}

cmd_texts() {
  require_running
  adb shell uiautomator dump /data/local/tmp/ui.xml >/dev/null
  adb shell cat /data/local/tmp/ui.xml | python3 -c '
import re, sys
import xml.etree.ElementTree as ET
for node in ET.fromstring(sys.stdin.read()).iter("node"):
    text = node.get("text") or node.get("content-desc")
    if not text:
        continue
    x1, y1, x2, y2 = map(int, re.findall(r"\d+", node.get("bounds")))
    print(f"{(x1 + x2) // 2:5} {(y1 + y2) // 2:5}  {text}")
'
}

cmd_screenshot() {
  require_running
  local file="${1:-$OUT/screenshot.png}"
  mkdir -p "$(dirname "$file")"
  adb exec-out screencap -p > "$file"
  echo "$file"
}

command="${1:-}"
[ $# -gt 0 ] && shift
case "$command" in
  start) cmd_start "$@" ;;
  install) cmd_install ;;
  ocr-test) cmd_ocr_test ;;
  import) cmd_import "$@" ;;
  anki) cmd_anki "$@" ;;
  yomitan) cmd_yomitan "$@" ;;
  fake-anki) cmd_fake_anki ;;
  view) cmd_view ;;
  settings) require_running; adb shell am start -a android.settings.SETTINGS >/dev/null ;;
  app) cmd_app ;;
  trigger) require_running; adb shell input keyevent KEYCODE_ASSIST ;;
  tap) require_running; adb shell input tap "${1:?x}" "${2:?y}" ;;
  texts) cmd_texts ;;
  screenshot) cmd_screenshot "$@" ;;
  logcat) require_running; adb logcat -d -s HiroiLookup:V HiroiImport:V HiroiSession:V AndroidRuntime:E ;;
  adb) require_running; adb "$@" ;;
  stop) remove_containers; echo "stopped" ;;
  *) awk 'NR > 2 && /^#/ { sub(/^# ?/, ""); print; next } NR > 2 { exit }' "$0"; exit 1 ;;
esac
