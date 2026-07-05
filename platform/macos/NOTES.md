# macOS host — implementation notes

Details that span the app, the `cc-platform-macos` crate, and the
`NEPacketTunnelProvider` extension. See `README.md` for the high-level role and
Phase 1 limitations.

## App Group id convention

The containing app and the packet-tunnel extension share a single **App Group**
container. It is the canonical channel for config, runtime state, and (in the
handoff design below) the utun fd metadata.

- Convention: `group.<reverse-dns-app-id>.tunnel`
- Phase 1 placeholder used across the stubs:
  **`group.dev.ccclash.app.tunnel`**

This exact string must match in all three places:

1. the app target's entitlements (`com.apple.security.application-groups`),
2. `PacketTunnel/PacketTunnel.entitlements` (already set to the placeholder),
3. `cc-platform-macos` via `MacosPlatform::with_app_group(...)` (the crate reads
   it back through `MacosPlatform::app_group()`).

The shared container is reachable in Swift with
`FileManager.default.containerURL(forSecurityApplicationGroupIdentifier:)` and,
from Rust, by resolving that same group container path handed down from the app.

## Entitlements

The extension (`PacketTunnel/PacketTunnel.entitlements`) declares:

- `com.apple.developer.networking.networkextension` = `[packet-tunnel-provider]`
  — authorizes creating/owning the `utun` device.
- `com.apple.security.application-groups` = `[group.dev.ccclash.app.tunnel]`
  — the shared container above.

The **containing app** needs the matching Network Extension + App Group
entitlements plus a provisioning profile from a signing team. None of this is
wired in Phase 1 (placeholders only) — see README "Known limitations".

## How the fd crosses into Rust

The frozen API models the TUN device as `TunHandle { raw: i64, mtu, name }`
where `raw` is the OS fd on Unix. On macOS the fd is created by the system for
the extension, so it originates *outside* the Rust core and must be carried in:

1. The app starts the tunnel; macOS launches `PacketTunnelProvider`.
2. In `startTunnel`, after `setTunnelNetworkSettings` succeeds, the extension
   resolves the raw fd backing `self.packetFlow`
   (`resolveTunnelFileDescriptor()` — Phase 1 returns `-1`). The real path reads
   the descriptor off the socket the packet flow wraps (a KVC hop such as
   `packetFlow.value(forKey: "socket")`) or dups the descriptor the system
   opened for the extension.
3. The extension passes that fd (as `Int64`) to the Rust core over a thin C ABI
   (e.g. `cc_platform_macos_open_tun_with_fd(fd, mtu)`), the mirror of
   `PlatformAdapter::open_tun(mtu)` returning a `TunHandle` whose `raw` is that
   fd.
4. On `stopTunnel`, the extension calls the core to release the fd
   (`close_tun`); the system tears down the utun device afterwards.

Ownership rule: the **extension owns the fd** the system gave it. Rust borrows
it for the tunnel's lifetime and must not `close()` it unless it was explicitly
`dup`'d across the boundary. This mirrors the API doc: "the core treats it
opaquely and returns ownership on stop."

Because the extension and the app run in **separate processes**, the fd (or a
dup) may need to be transferred over the App Group container path / an XPC hop
rather than passed as a plain integer; the exact mechanism is a Phase 2
decision, but the `Int64` handle contract to the core stays fixed either way.
