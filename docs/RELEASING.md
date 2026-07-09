# Releasing cc-clash

Build and release commands for all four platforms. The scripts live in
`scripts/` and are wrapped by `make` targets. Everything is final-shaped: the
same commands run in CI (`.github/workflows/release.yml`) and locally.

## TL;DR

```bash
# Native core library only (fast, no Flutter needed)
make core                       # host
make core-macos                 # universal .a for macOS
./scripts/build-core.sh ios android windows   # several at once

# Full app bundle for one platform (builds core, then flutter build)
make app P=macos                # or ios | android | windows | linux

# Full release: verify -> stamp version -> build -> checksums
make release V=0.2.0 P="macos android"
```

Set `BUILD_PROFILE=debug` for debug builds (default is `release`).
Set `FRB_CODEGEN=1` to run `flutter_rust_bridge_codegen` before the app build.

## What each script does

| Script | Role |
|--------|------|
| `scripts/common.sh` | shared helpers (paths, toolchain checks, profiles) |
| `scripts/build-core.sh` | compiles the `cc-ffi` native library per target → `dist/core/<platform>/` |
| `scripts/build-app.sh` | builds core, then `flutter build`, then stages the bundle → `dist/app/<platform>/` |
| `scripts/release.sh` | Rust gate → version stamp → build-app per platform → `SHA256SUMS` |

`cc-ffi` is declared `crate-type = ["staticlib", "cdylib", "rlib"]`, so it emits:
`.a` (iOS/macOS), `.dll` (Windows), `.so` (Android/Linux), `.dylib` (host).

## Per-platform prerequisites

| Platform | Toolchain | Notes |
|----------|-----------|-------|
| macOS | Xcode + CLT, Rust targets `aarch64/x86_64-apple-darwin` | `build-core.sh macos` lipo's a universal `.a` |
| iOS | Xcode, Apple Developer account, targets `aarch64-apple-ios`, `aarch64-apple-ios-sim` | app build uses `--no-codesign`; archive/sign in Xcode or fastlane |
| Android | Android SDK + NDK, `cargo install cargo-ndk`, `ANDROID_NDK_HOME` | produces `.apk` + `.aab` |
| Windows | Rust `x86_64-pc-windows-msvc`, VS Build Tools; wintun.dll bundled | cross-compile from non-Windows needs cargo-xwin; prefer a Windows runner |
| Linux (desktop) | GTK dev libs | optional desktop target |

The Rust core builds anywhere; **the app bundle steps require the Flutter SDK**
and the platform's native toolchain. Scripts detect missing tools and fail with
an actionable message instead of producing broken artifacts.

## Platform runner directories

The Flutter app is committed with only `lib/`, `test/` and `pubspec.yaml` — the
per-platform runner folders (`macos/`, `ios/`, `android/`, `windows/`,
`linux/`) are **tool-generated** and version-specific, so they are created on
demand. `build-app.sh` runs `flutter create --platforms=<p> .` automatically
when the runner is missing (this is what the "No <platform> desktop project
configured" error asks for). It is idempotent and never touches `lib/`.

> One-time integration per platform: after the runner is generated, the native
> project must be pointed at the core library from `dist/core/<platform>/`
> (link `libcc_ffi`) and, on mobile, embed the VpnService / Packet Tunnel
> modules under `platform/*`. Commit the runner dirs once configured. Until then
> the app builds and runs against the in-Dart `MockCcBridge`.

## Signing / notarization / store upload (needs secrets)

These are intentionally NOT done by `release.sh` (they require credentials).
Wire them as CI secrets in `.github/workflows/release.yml`:

- **macOS**: `codesign` + `xcrun notarytool submit` → staple → `.dmg`.
- **iOS**: Xcode Archive + `xcrun altool`/`Transporter` to App Store Connect.
- **Android**: `apksigner`/Play App Signing → upload `.aab` to Play Console.
- **Windows**: `signtool` (EV cert) → package `.msix`.

## Auto-update feed

After artifacts are signed and uploaded, publish `update.json` per the frozen
contract in [ci/release/UPDATE_FEED.md](../ci/release/UPDATE_FEED.md). The
`SHA256SUMS-<version>.txt` from `release.sh` provides the `sha256` values.

## Verified in this environment

`make core` and `make core-macos` were run successfully (universal
`libcc_ffi.a` containing `x86_64 arm64`). App-bundle and non-host native
targets require toolchains not installed here — see per-platform table.
