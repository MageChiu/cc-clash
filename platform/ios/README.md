# cc-clash — iOS Platform Host

This directory is owned by the **iOS Platform Agent**. It implements the frozen
**Platform Adapter API** (`rust/crates/cc-platform-api/src/lib.rs`) for iOS and
provides the Network Extension that carries traffic.

## Role

iOS is a **TUN-only** host. The data path is a Network Extension
`NEPacketTunnelProvider` (a *Packet Tunnel*). Capabilities are frozen as:

| Capability       | iOS   | Why |
|------------------|-------|-----|
| `system_proxy`   | false | iOS exposes no public system-proxy API |
| `tun`            | true  | via `NEPacketTunnelProvider` |
| `socket_protect` | false | iOS has no `protect()` primitive (that is Android) |

`set_system_proxy` / `clear_system_proxy` and `protect_socket` are therefore
structurally unsupported and return `8xxx` (`ErrorDomain::Platform`) errors,
except `clear_system_proxy` which is a no-op `Ok(())` (nothing was ever set).

## How the Rust core receives the tunnel fd

1. The Flutter app requests the tunnel; the system launches the Packet Tunnel
   extension process and instantiates `PacketTunnelProvider`
   (`PacketTunnel/PacketTunnelProvider.swift`).
2. `startTunnel` applies `NEPacketTunnelNetworkSettings`, after which packets
   flow through `self.packetFlow` (an `NEPacketTunnelFlow`) backed by a `utun`
   socket.
3. The raw `utun` **file descriptor** is captured in Swift and passed across the
   **flutter_rust_bridge** boundary into the Rust core.
4. The core hands it to `cc-platform-ios`, which returns it as
   `TunHandle { raw: <fd>, mtu, name }` from `open_tun`. On stop, `close_tun`
   releases the core's borrow; the extension owns the fd lifetime.

The Rust core links **in-process as a static library** (`staticlib`) inside the
extension target (see `NOTES.md`).

## Layout

```
platform/ios/
├── README.md                        # this file
├── NOTES.md                         # App Group / entitlements / linking / fd hand-off
├── cc-platform-ios/                 # Rust PlatformAdapter impl (standalone crate)
│   ├── Cargo.toml
│   └── src/lib.rs
└── PacketTunnel/                    # Network Extension (Packet Tunnel)
    ├── PacketTunnelProvider.swift
    ├── Info.plist
    └── PacketTunnel.entitlements
```

## Build prerequisites (not satisfied in this environment)

- **Xcode** (with the iOS SDK) and the Swift toolchain.
- An **Apple Developer account** for signing and provisioning profiles.
- **Network Extension** capability + the **Packet Tunnel** entitlement
  (`packet-tunnel-provider`) on both the app and extension targets.
- A shared **App Group** (`group.com.magechiu.ccclash`) enabled on both targets.
- Rust iOS targets installed (`rustup target add aarch64-apple-ios`, and
  `aarch64-apple-ios-sim` / `x86_64-apple-ios` for the simulator) to
  cross-compile `cc-platform-ios` + the core into a `staticlib`.

## Known limitations (Phase 1)

- **Structural stubs only.** All files define the *final* shape but contain no
  working tunnel: `open_tun` returns a placeholder `TunHandle { raw: -1 }` and
  no packets are pumped.
- **No real tunnel / fd capture.** The Swift extension marks (with `TODO(ios)`)
  where the `utun` fd is resolved from `self.packetFlow` and forwarded to the
  core, but does not yet implement it.
- **Signing / provisioning not configured.** Bundle ids, versions, and the App
  Group id use placeholders; no `.xcodeproj`, provisioning profiles, or Team id
  are set up.
- **Not buildable here.** The Xcode/Swift toolchain is absent; nothing in this
  directory has been compiled. `cc-platform-ios` is a standalone Cargo crate
  intentionally excluded from the `rust/` workspace.
