//
//  PacketTunnelProvider.swift
//  cc-clash — macOS Network Extension (packet-tunnel-provider)
//
//  STRUCTURAL STUB (Phase 1). This file lays down the final lifecycle shape of
//  the NEPacketTunnelProvider that owns the `utun` device on macOS. It does NOT
//  compile as-is into a running extension yet: signing, the App Group, and the
//  bridge symbols into the Rust core are not configured (see ../README.md
//  "Known limitations (Phase 1)" and ../NOTES.md).
//
//  Data path: the app triggers this extension; macOS creates a utun device and
//  exposes it through `self.packetFlow`. We resolve the underlying file
//  descriptor and hand that fd (as an Int64) to the Rust core, which then reads
//  and writes packets directly. On stop we return ownership and tear down.
//

import Foundation
import NetworkExtension

// MARK: - Bridge into the Rust core (cc-ffi / cc-platform-macos)
//
// These symbols are provided by the statically linked Rust core once the FFI
// surface is generated (flutter_rust_bridge for the app; a thin C ABI for this
// extension). Declared here so the lifecycle below reads end-to-end. In Phase 1
// they are commented out because the static lib is not linked into the
// extension target yet.
//
// @_silgen_name("cc_platform_macos_open_tun_with_fd")
// func cc_platform_macos_open_tun_with_fd(_ fd: Int64, _ mtu: UInt32) -> Int32
//
// @_silgen_name("cc_platform_macos_close_tun")
// func cc_platform_macos_close_tun() -> Int32

/// The packet-tunnel provider. One instance per active VPN session.
class PacketTunnelProvider: NEPacketTunnelProvider {

    /// Default MTU handed to the core. Kept in sync with `open_tun(mtu)` on the
    /// Rust side.
    private let defaultMTU: UInt32 = 1500

    // MARK: Lifecycle

    /// Called by the system when the VPN is asked to come up.
    override func startTunnel(
        options: [String: NSObject]?,
        completionHandler: @escaping (Error?) -> Void
    ) {
        // 1. Configure the tunnel's virtual interface (addresses, DNS, routes).
        //    The core supplies the concrete values via the App Group container;
        //    placeholders below show the required shape.
        let settings = NEPacketTunnelNetworkSettings(
            tunnelRemoteAddress: "127.0.0.1"
        )
        settings.mtu = NSNumber(value: defaultMTU)

        let ipv4 = NEIPv4Settings(addresses: ["198.18.0.1"], subnetMasks: ["255.255.255.0"])
        // TODO(phase-2): install real included/excluded routes from core config.
        ipv4.includedRoutes = [NEIPv4Route.default()]
        settings.ipv4Settings = ipv4

        let dns = NEDNSSettings(servers: ["198.18.0.2"])
        settings.dnsSettings = dns

        setTunnelNetworkSettings(settings) { [weak self] error in
            guard let self = self else { return }
            if let error = error {
                completionHandler(error)
                return
            }

            // 2. Capture the utun file descriptor.
            //
            //    macOS does not expose the fd publicly; the established pattern
            //    is to read it off the socket that backs `self.packetFlow`.
            //    Resolve it here and hand it to the Rust core.
            let fd = self.resolveTunnelFileDescriptor()

            // 3. Hand the fd to the Rust core. This is where open_tun(mtu) on
            //    the Rust side receives its TunHandle.raw.
            //
            //    let rc = cc_platform_macos_open_tun_with_fd(Int64(fd), self.defaultMTU)
            //    guard rc == 0 else {
            //        completionHandler(NSError(domain: "cc-clash.platform",
            //                                  code: 8010 /* OPEN_TUN_FAILED */))
            //        return
            //    }
            _ = fd // silence unused in the Phase 1 stub

            // 4. Signal the system the tunnel is up.
            completionHandler(nil)
        }
    }

    /// Called by the system when the VPN is asked to go down.
    override func stopTunnel(
        with reason: NEProviderStopReason,
        completionHandler: @escaping () -> Void
    ) {
        // Tell the Rust core to release the fd; the system tears down the utun
        // device once this returns.
        //
        // _ = cc_platform_macos_close_tun()
        _ = reason
        completionHandler()
    }

    /// Optional IPC from the containing app (e.g. config reload, stats pull).
    override func handleAppMessage(
        _ messageData: Data,
        completionHandler: ((Data?) -> Void)?
    ) {
        // TODO(phase-2): route app<->extension control messages. Payloads are
        // also mirrored through the shared App Group container (see NOTES.md).
        _ = messageData
        completionHandler?(nil)
    }

    // MARK: - Helpers

    /// Resolve the raw file descriptor backing the packet flow / utun device.
    ///
    /// Phase 1 returns the invalid sentinel `-1`. The real implementation reads
    /// the fd from the socket that `packetFlow` wraps (via a KVC hop such as
    /// `self.packetFlow.value(forKey: "socket")`) or dups the descriptor the
    /// system opened for the extension. See ../NOTES.md "How the fd crosses
    /// into Rust".
    private func resolveTunnelFileDescriptor() -> Int32 {
        // TODO(phase-2): extract the actual utun fd.
        return -1
    }
}
