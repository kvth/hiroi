#!/usr/bin/env bash
# Runs a command in the desktop build container (Containerfile.desktop) with the worktree at
# /work, the host's Rust toolchain and cargo caches, and a target directory of its own
# (rust/target-desktop), so host and container builds don't invalidate each other.
#   rust/containers/desktop.sh cargo build -p hiroi-desktop
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# The C++ sources of the on-device translation (crates/hiroi-translation), kept between builds
SOURCES="${HIROI_NATIVE_SOURCES:-${XDG_CACHE_HOME:-$HOME/.cache}/hiroi/native-sources}"
mkdir -p "$SOURCES"
exec podman run --rm -i --userns=keep-id --network=host \
  -v "$ROOT:/work" -v "$HOME/.cargo:/cargo" -v "$HOME/.rustup:/rustup" -v "$SOURCES:/native-sources" \
  -e CARGO_HOME=/cargo -e RUSTUP_HOME=/rustup -e PATH=/cargo/bin:/usr/local/bin:/usr/bin:/bin \
  -e CARGO_TARGET_DIR=/work/rust/target-desktop -e HIROI_NATIVE_SOURCES=/native-sources -e HOME=/tmp \
  -w /work/rust hiroi-desktop-build "$@"
