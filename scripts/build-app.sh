#!/usr/bin/env bash
# Build & package the cc-clash Flutter app for a platform, linking the native
# cc-ffi core built by build-core.sh.
#
# Usage:
#   scripts/build-app.sh <platform>
# Platforms: macos | ios | android | windows | linux
#
# Env:
#   BUILD_PROFILE=release|debug   (default: release)
#   FRB_CODEGEN=1                 run flutter_rust_bridge codegen first
#
# Output: platform bundle under dist/app/<platform>/

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

flutter_release_flag() { [ "$BUILD_PROFILE" = "release" ] && echo "--release" || echo "--debug"; }

frb_codegen() {
  [ "${FRB_CODEGEN:-0}" = "1" ] || return 0
  require flutter_rust_bridge_codegen "Install: dart pub global activate flutter_rust_bridge_codegen"
  log "Running flutter_rust_bridge codegen"
  ( cd "$FLUTTER_DIR" && flutter_rust_bridge_codegen generate )
}

pubget() {
  require flutter "Install Flutter: https://docs.flutter.dev/get-started/install"
  ( cd "$FLUTTER_DIR" && flutter pub get )
}

# Generate the platform runner (macos/ ios/ android/ windows/ linux/) if it is
# missing. Idempotent: `flutter create` only adds the runner scaffolding and
# never overwrites lib/. This is what Flutter's "no <platform> project
# configured" error asks for, done automatically.
ensure_platform() { # <platform>
  local p="$1"
  if [ ! -d "$FLUTTER_DIR/$p" ]; then
    log "No $p runner found — generating it (flutter create --platforms=$p)"
    ( cd "$FLUTTER_DIR" && flutter create --platforms="$p" --project-name cc_clash . )
  fi
}

collect() { # <platform> <src-glob>
  local out="$DIST_DIR/app/$1"; mkdir -p "$out"
  # shellcheck disable=SC2086
  cp -R $2 "$out/" 2>/dev/null || warn "no artifact matched: $2"
  log "-> $out"
}

case "${1:-}" in
  macos)
    "$(dirname "${BASH_SOURCE[0]}")/build-core.sh" macos
    pubget; ensure_platform macos; frb_codegen
    ( cd "$FLUTTER_DIR" && flutter build macos $(flutter_release_flag) )
    collect macos "$FLUTTER_DIR/build/macos/Build/Products/*/cc_clash.app"
    ;;
  ios)
    "$(dirname "${BASH_SOURCE[0]}")/build-core.sh" ios
    pubget; ensure_platform ios; frb_codegen
    # --no-codesign for CI; drop it for a signed local/archive build.
    ( cd "$FLUTTER_DIR" && flutter build ios $(flutter_release_flag) --no-codesign )
    collect ios "$FLUTTER_DIR/build/ios/iphoneos/Runner.app"
    log "For App Store: open ios/Runner.xcworkspace and Archive, or use scripts/release.sh ios"
    ;;
  android)
    "$(dirname "${BASH_SOURCE[0]}")/build-core.sh" android
    pubget; ensure_platform android; frb_codegen
    ( cd "$FLUTTER_DIR" && flutter build apk $(flutter_release_flag) && flutter build appbundle $(flutter_release_flag) )
    collect android "$FLUTTER_DIR/build/app/outputs/flutter-apk/*.apk"
    collect android "$FLUTTER_DIR/build/app/outputs/bundle/release/*.aab"
    ;;
  windows)
    "$(dirname "${BASH_SOURCE[0]}")/build-core.sh" windows
    pubget; ensure_platform windows; frb_codegen
    ( cd "$FLUTTER_DIR" && flutter build windows $(flutter_release_flag) )
    collect windows "$FLUTTER_DIR/build/windows/x64/runner/Release/*"
    ;;
  linux)
    "$(dirname "${BASH_SOURCE[0]}")/build-core.sh" linux
    pubget; ensure_platform linux; frb_codegen
    ( cd "$FLUTTER_DIR" && flutter build linux $(flutter_release_flag) )
    collect linux "$FLUTTER_DIR/build/linux/x64/release/bundle/*"
    ;;
  ""|-h|--help)
    echo "Usage: scripts/build-app.sh <macos|ios|android|windows|linux>"; exit 0 ;;
  *)
    die "Unknown platform '$1'. Use: macos ios android windows linux" ;;
esac

log "App build complete for $1."
