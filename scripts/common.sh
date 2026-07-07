#!/usr/bin/env bash
# Shared helpers for cc-clash build/release scripts.
# Sourced by the other scripts in this directory.

set -euo pipefail

# Repo root = parent of this scripts/ directory.
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
RUST_DIR="$REPO_ROOT/rust"
FLUTTER_DIR="$REPO_ROOT/apps/flutter"
DIST_DIR="$REPO_ROOT/dist"

# The Rust crate that emits the native library the app links against.
FFI_CRATE="cc-ffi"
FFI_LIB_BASENAME="cc_ffi" # cdylib/staticlib base name (libcc_ffi.*)

log()  { printf '\033[1;34m[cc-clash]\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33m[cc-clash] WARN:\033[0m %s\n' "$*" >&2; }
die()  { printf '\033[1;31m[cc-clash] ERROR:\033[0m %s\n' "$*" >&2; exit 1; }

have() { command -v "$1" >/dev/null 2>&1; }

require() {
  have "$1" || die "'$1' not found on PATH. $2"
}

# Ensure a rustup target is installed (installs it if missing).
ensure_rust_target() {
  local target="$1"
  require rustup "Install Rust from https://rustup.rs"
  if ! rustup target list --installed | grep -qx "$target"; then
    log "Installing Rust target $target"
    rustup target add "$target"
  fi
}

# BUILD_PROFILE controls release vs debug (default: release).
: "${BUILD_PROFILE:=release}"
cargo_profile_flag() { [ "$BUILD_PROFILE" = "release" ] && echo "--release" || echo ""; }
profile_dir()        { [ "$BUILD_PROFILE" = "release" ] && echo "release"   || echo "debug"; }

mkdir_dist() { mkdir -p "$DIST_DIR"; }
