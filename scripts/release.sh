#!/usr/bin/env bash
# Release orchestrator: verify -> version-stamp -> build -> package -> checksums.
# Produces distributable artifacts + a SHA256SUMS file the auto-update feed
# (ci/release/UPDATE_FEED.md) consumes.
#
# Usage:
#   scripts/release.sh <version> [platform ...]
# Example:
#   scripts/release.sh 0.2.0 macos android
# Platforms default to whatever the host can build.
#
# This does NOT sign/notarize/upload by itself — those steps require secrets and
# are called out where they belong (TODO markers + docs/RELEASING.md).

source "$(dirname "${BASH_SOURCE[0]}")/common.sh"

VERSION="${1:-}"
[ -n "$VERSION" ] || die "Provide a semver, e.g. scripts/release.sh 0.2.0"
shift || true
PLATFORMS=("$@")

# Default platform set by host OS if none given.
if [ ${#PLATFORMS[@]} -eq 0 ]; then
  case "$(uname -s)" in
    Darwin) PLATFORMS=(macos ios android) ;;
    Linux)  PLATFORMS=(linux android) ;;
    *)      PLATFORMS=(windows) ;;
  esac
fi

verify() {
  log "Verifying Rust gate (fmt, clippy, test)"
  ( cd "$RUST_DIR"
    cargo fmt --all --check
    cargo clippy --all-targets -- -D warnings
    cargo test --workspace )
}

stamp_version() {
  log "Stamping version $VERSION"
  # Rust workspace version.
  # (kept manual/reviewed — sed on the [workspace.package] version line)
  local wf="$RUST_DIR/Cargo.toml"
  sed -i.bak -E "s/^version = \"[0-9]+\.[0-9]+\.[0-9]+\"/version = \"$VERSION\"/" "$wf" && rm -f "$wf.bak"
  # Flutter version.
  local pf="$FLUTTER_DIR/pubspec.yaml"
  sed -i.bak -E "s/^version: .*/version: $VERSION/" "$pf" && rm -f "$pf.bak"
  log "Set version=$VERSION in Cargo.toml and pubspec.yaml (review before committing)"
}

build_all() {
  for p in "${PLATFORMS[@]}"; do
    log "=== Building release artifact: $p ==="
    BUILD_PROFILE=release "$(dirname "${BASH_SOURCE[0]}")/build-app.sh" "$p" \
      || warn "build for $p failed or toolchain missing — skipping (see docs/RELEASING.md)"
  done
}

checksums() {
  mkdir_dist
  local sums="$DIST_DIR/SHA256SUMS-$VERSION.txt"
  : > "$sums"
  if have shasum; then HASH="shasum -a 256"; else HASH="sha256sum"; fi
  ( cd "$DIST_DIR/app" 2>/dev/null && find . -type f \
      \( -name "*.app" -o -name "*.apk" -o -name "*.aab" -o -name "*.exe" -o -name "*.dll" -o -name "*.dmg" -o -name "*.msix" \) \
      -exec $HASH {} \; >> "$sums" ) || true
  log "Checksums -> $sums"
  cat "$sums" 2>/dev/null || true
}

log "Release $VERSION for: ${PLATFORMS[*]}"
verify
stamp_version
build_all
checksums
log "Release build finished. Next: sign/notarize/upload + publish update feed (docs/RELEASING.md)."
