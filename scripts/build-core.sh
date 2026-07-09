#!/usr/bin/env bash
# Build the native cc-ffi core library for one or more platforms.
#
# Usage:
#   scripts/build-core.sh [platform ...]
# Platforms: macos, ios, android, windows, linux, host (default: host)
#
# Env:
#   BUILD_PROFILE=release|debug   (default: release)
#   ANDROID_ABIS="arm64-v8a armeabi-v7a x86_64"  (android only)
#
# Output: native libraries under dist/core/<platform>/...

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

build_host() {
  log "Building $FFI_CRATE for host ($BUILD_PROFILE)"
  ( cd "$RUST_DIR" && cargo build -p "$FFI_CRATE" $(cargo_profile_flag) )
  local out="$DIST_DIR/core/host"; mkdir -p "$out"
  cp "$RUST_DIR/target/$(profile_dir)/"lib${FFI_LIB_BASENAME}.* "$out/" 2>/dev/null || true
  log "-> $out"
}

build_macos() {
  log "Building $FFI_CRATE universal static lib for macOS ($BUILD_PROFILE)"
  ensure_rust_target aarch64-apple-darwin
  ensure_rust_target x86_64-apple-darwin
  ( cd "$RUST_DIR"
    cargo build -p "$FFI_CRATE" $(cargo_profile_flag) --target aarch64-apple-darwin
    cargo build -p "$FFI_CRATE" $(cargo_profile_flag) --target x86_64-apple-darwin )
  local out="$DIST_DIR/core/macos"; mkdir -p "$out"
  require lipo "Install Xcode command line tools: xcode-select --install"
  lipo -create \
    "$RUST_DIR/target/aarch64-apple-darwin/$(profile_dir)/lib${FFI_LIB_BASENAME}.a" \
    "$RUST_DIR/target/x86_64-apple-darwin/$(profile_dir)/lib${FFI_LIB_BASENAME}.a" \
    -output "$out/lib${FFI_LIB_BASENAME}.a"
  log "-> $out/lib${FFI_LIB_BASENAME}.a (universal)"
}

build_ios() {
  log "Building $FFI_CRATE static libs for iOS (device + simulator)"
  ensure_rust_target aarch64-apple-ios          # device
  ensure_rust_target aarch64-apple-ios-sim      # arm64 simulator
  ( cd "$RUST_DIR"
    cargo build -p "$FFI_CRATE" $(cargo_profile_flag) --target aarch64-apple-ios
    cargo build -p "$FFI_CRATE" $(cargo_profile_flag) --target aarch64-apple-ios-sim )
  local out="$DIST_DIR/core/ios"; mkdir -p "$out"
  cp "$RUST_DIR/target/aarch64-apple-ios/$(profile_dir)/lib${FFI_LIB_BASENAME}.a"     "$out/lib${FFI_LIB_BASENAME}-device.a"
  cp "$RUST_DIR/target/aarch64-apple-ios-sim/$(profile_dir)/lib${FFI_LIB_BASENAME}.a" "$out/lib${FFI_LIB_BASENAME}-sim.a"
  log "-> $out (link the device lib into the app + Packet Tunnel extension)"
}

build_android() {
  : "${ANDROID_ABIS:=arm64-v8a armeabi-v7a x86_64}"
  log "Building $FFI_CRATE .so for Android ABIs: $ANDROID_ABIS"
  require cargo-ndk "Install with: cargo install cargo-ndk  (and set ANDROID_NDK_HOME)"
  [ -n "${ANDROID_NDK_HOME:-}" ] || warn "ANDROID_NDK_HOME is not set; cargo-ndk may fail to find the NDK"
  local out="$DIST_DIR/core/android"; mkdir -p "$out"
  local ndk_args=()
  for abi in $ANDROID_ABIS; do ndk_args+=(-t "$abi"); done
  ( cd "$RUST_DIR" && cargo ndk "${ndk_args[@]}" -o "$out" build -p "$FFI_CRATE" $(cargo_profile_flag) )
  log "-> $out/<abi>/lib${FFI_LIB_BASENAME}.so"
}

build_windows() {
  log "Building $FFI_CRATE .dll for Windows (x86_64)"
  ensure_rust_target x86_64-pc-windows-msvc
  ( cd "$RUST_DIR" && cargo build -p "$FFI_CRATE" $(cargo_profile_flag) --target x86_64-pc-windows-msvc )
  local out="$DIST_DIR/core/windows"; mkdir -p "$out"
  cp "$RUST_DIR/target/x86_64-pc-windows-msvc/$(profile_dir)/${FFI_LIB_BASENAME}.dll" "$out/" 2>/dev/null \
    || warn "DLL not found — cross-compiling to MSVC from non-Windows needs xwin/cargo-xwin; build on a Windows runner instead."
  log "-> $out"
}

build_linux() {
  log "Building $FFI_CRATE .so for Linux (x86_64)"
  ensure_rust_target x86_64-unknown-linux-gnu
  ( cd "$RUST_DIR" && cargo build -p "$FFI_CRATE" $(cargo_profile_flag) --target x86_64-unknown-linux-gnu )
  local out="$DIST_DIR/core/linux"; mkdir -p "$out"
  cp "$RUST_DIR/target/x86_64-unknown-linux-gnu/$(profile_dir)/lib${FFI_LIB_BASENAME}.so" "$out/" 2>/dev/null || true
  log "-> $out"
}

main() {
  mkdir_dist
  local platforms=("$@")
  [ ${#platforms[@]} -eq 0 ] && platforms=(host)
  for p in "${platforms[@]}"; do
    case "$p" in
      host)    build_host ;;
      macos)   build_macos ;;
      ios)     build_ios ;;
      android) build_android ;;
      windows) build_windows ;;
      linux)   build_linux ;;
      *) die "Unknown platform '$p'. Use: macos ios android windows linux host" ;;
    esac
  done
  log "Core build complete."
}

main "$@"
