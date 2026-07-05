# iOS Host — Implementation Notes

Practical conventions for wiring the containing app, the Packet Tunnel
extension, and the Rust core together. Phase-1 stubs; values below are the
intended final shape.

## App Group id convention

- Canonical id: **`group.com.magechiu.ccclash`**.
- Enabled on **both** targets (container app + `PacketTunnel` extension) so they
  share a container. It appears in each target's `.entitlements` under
  `com.apple.security.application-groups`.
- Used to pass the active `Profile` and runtime state between the app and the
  extension process (they do not share memory). Resolve the shared directory via
  `FileManager.containerURL(forSecurityApplicationGroupIdentifier:)`.
- If the id changes it must change in lockstep in `PacketTunnel.entitlements`,
  the app's entitlements, and any `containerURL(...)` lookups.

## Entitlements

- Extension (`PacketTunnel/PacketTunnel.entitlements`):
  - `com.apple.developer.networking.networkextension` → `packet-tunnel-provider`
  - `com.apple.security.application-groups` → `group.com.magechiu.ccclash`
- Container app needs the matching Network Extension capability and the same
  App Group. The Packet Tunnel entitlement requires an explicit request/approval
  from Apple on the developer account.

## Static-lib linking (Rust core into the extension)

- `cc-platform-ios` (and the core it depends on) compile to a Rust `staticlib`
  (`.a`) via `cargo build --target aarch64-apple-ios` (+ simulator targets).
  Build a fat/`.xcframework` archive to cover device + simulator slices.
- The `.a` is linked into the **PacketTunnel extension target** (not just the
  app), because the tunnel runs entirely inside the extension process.
- Symbols are exposed through **flutter_rust_bridge**; the generated bindings
  are what Swift calls to hand over the fd and drive start/stop.
- Keep the core's memory budget small: iOS Network Extensions run under a tight
  memory limit (historically ~15 MB, ~50 MB on newer OSes).

## fd hand-off

1. `startTunnel` applies `NEPacketTunnelNetworkSettings`; afterwards
   `self.packetFlow` (`NEPacketTunnelFlow`) is a live `utun` socket.
2. Resolve its raw `Int32` file descriptor (see `TODO(ios)` in
   `PacketTunnelProvider.swift`).
3. Pass the fd (as `i64`) into the core over flutter_rust_bridge. The core calls
   `cc-platform-ios::open_tun`, which returns `TunHandle { raw: fd, mtu, name }`.
4. The **extension owns the fd's lifetime**. `close_tun` / `stopTunnel` only
   release the core's borrow; do not `close()` the fd from Rust.
5. Alternative (if the raw fd cannot be borrowed safely): pump packets via
   `packetFlow.readPackets(completionHandler:)` / `writePackets(_:withProtocols:)`
   and give the core a bridged handle instead of a bare fd.
