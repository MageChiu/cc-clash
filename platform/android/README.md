# cc-clash — Android Platform Agent

This directory is owned by the **Android Platform Agent**. It provides the
Android implementation of the frozen **Platform Adapter API**
(`rust/crates/cc-platform-api/src/lib.rs`) plus the Android app-side pieces
(`VpnService`) that back it.

## Role

Android is a **TUN-only** host. There is no programmatic system-proxy that
covers arbitrary apps, so the adapter advertises:

```
capabilities() = { system_proxy: false, tun: true, socket_protect: true }
```

The Rust core links in-process via `flutter_rust_bridge` (JNI). The Flutter app
targets Android; this module supplies the native VPN plumbing.

## Data path (TUN-only, frozen)

1. The user grants VPN consent; Android starts `CcVpnService` (a `VpnService`).
2. `CcVpnService` builds a `VpnService.Builder`, calls `establish()` to get a
   `ParcelFileDescriptor` for the TUN interface.
3. The PFD's raw fd is **detached** (`detachFd()`) and handed to the Rust core.
   In the adapter this surfaces from `open_tun(mtu)` as `TunHandle.raw`.
4. The core reads/writes IP packets on that fd. Ownership of the fd now belongs
   to the core until it calls `close_tun`.
5. For every outbound socket the core creates, it calls `protect_socket(fd)`,
   which maps to `VpnService.protect(int)` so that socket's traffic bypasses the
   VPN routing loop (no infinite loop back into the TUN).
6. `network_state()` reports connectivity (later: `ConnectivityManager`).
7. `set_system_proxy` / `clear_system_proxy` return an `8xxx` "unsupported"
   `CcError` — Android never uses the system-proxy path.

`VpnService` exists in the tree from day one (`vpnservice/`).

## Layout

```
platform/android/
├── README.md                      # this file
├── NOTES.md                       # cargo-ndk JNI bridging + fd ownership
├── cc-platform-android/           # Rust crate: PlatformAdapter impl (stubs)
│   ├── Cargo.toml                 # standalone, path deps into ../../../rust
│   └── src/lib.rs
└── vpnservice/
    └── src/main/
        ├── AndroidManifest.xml    # VpnService + BIND_VPN_SERVICE + intent-filter
        └── kotlin/net/ccclash/vpn/CcVpnService.kt
```

## Build prerequisites

Android SDK/Gradle/NDK are **not** installed in this workspace, so nothing here
is built or wired yet. On a full dev machine you will need:

- **Android SDK** + platform tools, and the **Android NDK** (r26+).
- **Gradle** (via the app module / Flutter's Android tooling).
- **Flutter** (the app is Flutter-based) with `flutter_rust_bridge`.
- **Rust** with the Android targets:
  `rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android`
- **cargo-ndk** (`cargo install cargo-ndk`) to cross-compile `cc-platform-android`
  into `.so`s the app packages. See `NOTES.md`.

## Known limitations (Phase 1)

- **Structural stubs only.** The `PlatformAdapter` methods return placeholders:
  `open_tun` yields a `TunHandle { raw: -1 }`, `protect_socket` / `network_state`
  return `Ok`/placeholder values, and the system-proxy methods return the
  `8xxx` unsupported error.
- **No real VPN established.** `CcVpnService` shows the `Builder`/`establish()`/
  `detachFd()` shape but is not started by, nor connected to, the core.
- **No NDK build wired.** There is no Gradle project, no `cargo-ndk`
  invocation, and no generated JNI bindings yet.
- **No JNI bridge.** The `TODO(jni)` markers in `src/lib.rs` and
  `CcVpnService.kt` denote where calls must cross into `VpnService`.
