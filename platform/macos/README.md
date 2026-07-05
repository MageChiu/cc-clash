# cc-clash — macOS Platform Host

This directory is the **macOS platform host** for cc-clash. It owns everything
macOS-specific and implements the workspace's **frozen Platform Adapter API**
(`rust/crates/cc-platform-api`). Nothing outside `platform/macos/` is written
from here.

The host is the OS-facing edge of the app: the Flutter UI (targeting macOS) and
the Rust core run in-process, and this layer performs the privileged, macOS-only
side effects the core requests through the `PlatformAdapter` trait.

## Two data paths

macOS advertises **both** modes the frozen API expresses (`capabilities()`
returns `system_proxy: true, tun: true, socket_protect: false`):

1. **System proxy (SystemConfiguration)** — `set_system_proxy` / `clear_system_proxy`
   point the OS HTTP/HTTPS/SOCKS proxy at the core's local inbound. Implemented
   via `SCDynamicStore` (preferred) with a `networksetup(8)` CLI fallback.
   Requires admin authorization at runtime.

2. **TUN / VPN (NEPacketTunnelProvider)** — `open_tun` / `close_tun` bring up a
   `utun` device through a **Network Extension** (`PacketTunnel/`). The extension
   is a separate, signed bundle; macOS creates the utun device and the extension
   hands its file descriptor to the Rust core, which then reads/writes packets
   directly.

`protect_socket` is a no-op on macOS: there is no Android-style `protect()`
primitive; the packet-tunnel provider excludes its own control traffic via the
system.

## How the Rust core plugs in

- The Rust core is linked **in-process** with the Flutter app via
  `flutter_rust_bridge` (a static/`cdylib` core library).
- `cc-platform-macos` (this dir's `Cargo.toml` + `src/lib.rs`) implements
  `PlatformAdapter` for macOS and is what the core calls for OS side effects.
  It depends on `cc-platform-api` and `cc-contracts` by path and is a
  **standalone crate** — deliberately *not* a member of the `rust/` workspace —
  so it can be built only on a macOS toolchain. It will be wired into CI (and
  possibly the workspace) when macOS CI lands.
- The Network Extension (`PacketTunnel/`) is a separate signed bundle. It links
  a thin C ABI exported by the core to hand over the utun fd (see
  `NOTES.md`). Platform errors use the `8000–8999` code range
  (`ErrorDomain::Platform`); named codes live in `src/lib.rs` (`mod codes`).

## Layout

```
platform/macos/
  README.md                         # this file
  NOTES.md                          # App Group + entitlements + fd handoff
  Cargo.toml                        # cc-platform-macos crate (standalone)
  src/lib.rs                        # PlatformAdapter impl (Phase 1 stubs)
  PacketTunnel/
    PacketTunnelProvider.swift      # NEPacketTunnelProvider lifecycle stub
    Info.plist                      # extension declaration stub
    PacketTunnel.entitlements       # App Group + packet-tunnel-provider stub
```

## Build prerequisites

- **Xcode** (full toolchain, not just Command Line Tools) with the Swift
  compiler and the Network Extension framework SDK.
- An **Apple Developer account / signing team** capable of provisioning the
  Network Extension. Both the app and the extension must be code-signed with a
  provisioning profile that authorizes:
  - the **Network Extension** capability (`packet-tunnel-provider`), and
  - a shared **App Group** (see `NOTES.md`).
- A Rust toolchain (`rustup`, edition 2021 / rust 1.89) targeting
  `aarch64-apple-darwin` / `x86_64-apple-darwin` to build the core static lib.
- `flutter` with macOS desktop support enabled.

## Known limitations (Phase 1)

- **Structural stubs only.** Every `PlatformAdapter` method returns
  `Ok`/placeholder values. `open_tun` returns a `TunHandle` with the invalid fd
  sentinel `-1`; `network_state` returns a hard-coded reachable `en0`.
- **No real syscalls.** No `SCDynamicStore`/`networksetup` mutation, no utun
  device creation, no reachability query. Real API calls are gated behind
  `#[cfg(target_os = "macos")]` blocks marked `TODO(phase-2)`, while a portable
  stub body always runs so the crate builds and lints on any host.
- **Extension is a stub.** `PacketTunnelProvider.swift` lays down the
  `startTunnel`/`stopTunnel` lifecycle and shows where the utun fd is captured
  and handed to Rust, but the fd resolution returns `-1` and the FFI bridge
  symbols are commented out.
- **Signing not configured.** Bundle ids, the App Group, provisioning profiles,
  and entitlements authorization are placeholders. The extension cannot be built
  or loaded until a signing team is set.
- **Not in CI.** The crate is not a workspace member and is not yet compiled;
  the Swift/Xcode toolchain is not installed in the current environment.
