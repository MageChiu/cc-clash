//
//  PacketTunnelProvider.swift
//  cc-clash — iOS Packet Tunnel (Network Extension)
//
//  Phase-1 structural stub. Subclasses `NEPacketTunnelProvider` and lays down
//  the start/stop lifecycle plus the exact seams where the `utun` file
//  descriptor is captured and handed to the Rust core (`cc-platform-ios`) over
//  the flutter_rust_bridge boundary.
//
//  NOTE: This target does NOT build here — the Xcode/Swift toolchain is not
//  installed and signing/provisioning are not configured (see README "Known
//  limitations (Phase 1)"). It defines the final interface shape only.
//

import NetworkExtension
import os.log

/// Packet Tunnel provider hosting the cc-clash Rust core.
///
/// The system instantiates this class inside the Network Extension process when
/// the containing app starts the tunnel. The provider owns the tunnel lifetime;
/// the Rust core merely borrows the `utun` fd for the duration.
final class PacketTunnelProvider: NEPacketTunnelProvider {

    private let log = OSLog(subsystem: "com.magechiu.ccclash.PacketTunnel", category: "tunnel")

    /// Default tunnel MTU handed to the core's `open_tun(mtu:)`.
    private static let tunnelMTU: NSNumber = 1500

    // MARK: - Lifecycle

    override func startTunnel(
        options: [String: NSObject]?,
        completionHandler: @escaping (Error?) -> Void
    ) {
        os_log("startTunnel", log: log, type: .info)

        // 1. Configure the virtual interface. The tunnel remote address is a
        //    placeholder; real routes/DNS are derived from the active profile
        //    (delivered via the shared App Group container — see NOTES.md).
        let settings = NEPacketTunnelNetworkSettings(tunnelRemoteAddress: "127.0.0.1")
        let ipv4 = NEIPv4Settings(addresses: ["198.18.0.1"], subnetMasks: ["255.255.0.0"])
        ipv4.includedRoutes = [NEIPv4Route.default()]
        settings.ipv4Settings = ipv4
        settings.mtu = Self.tunnelMTU

        setTunnelNetworkSettings(settings) { [weak self] error in
            guard let self else { return }
            if let error {
                os_log("setTunnelNetworkSettings failed: %{public}@",
                       log: self.log, type: .error, String(describing: error))
                completionHandler(error)
                return
            }

            // 2. Capture the utun file descriptor.
            //    `self.packetFlow` (an `NEPacketTunnelFlow`) is backed by a
            //    `utun` socket. The raw fd is what the Rust core's
            //    `PlatformAdapter::open_tun` returns as `TunHandle.raw`.
            //
            // TODO(ios): resolve the descriptor from `self.packetFlow`. Two
            //   viable strategies:
            //     a) reflect the private `socket.fileDescriptor` ivar, or
            //     b) drive I/O purely through
            //        `packetFlow.readPackets`/`writePackets` and pass a bridged
            //        handle to the core.
            //   let tunFd: Int32 = self.captureUtunFd()
            //
            // 3. Hand the fd to the Rust core over flutter_rust_bridge, e.g.:
            //     ccclash_bridge_open_tun(fd: tunFd, mtu: Self.tunnelMTU.int32Value)
            //   The core wires it into `cc-platform-ios::open_tun` -> TunHandle.

            os_log("tunnel network settings applied (stub)", log: self.log, type: .info)
            completionHandler(nil)
        }
    }

    override func stopTunnel(
        with reason: NEProviderStopReason,
        completionHandler: @escaping () -> Void
    ) {
        os_log("stopTunnel: %{public}d", log: log, type: .info, reason.rawValue)

        // TODO(ios): signal the Rust core to release its borrow of the fd
        //   (`cc-platform-ios::close_tun`) and stop packet pumps before the
        //   extension process is torn down, e.g. `ccclash_bridge_close_tun()`.

        completionHandler()
    }

    override func handleAppMessage(
        _ messageData: Data,
        completionHandler: ((Data?) -> Void)?
    ) {
        // TODO(ios): optional IPC channel from the containing app (status
        //   queries, profile reloads). Forward to the core as needed.
        completionHandler?(nil)
    }
}
