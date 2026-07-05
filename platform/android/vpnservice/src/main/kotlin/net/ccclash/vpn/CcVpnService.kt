package net.ccclash.vpn

import android.content.Intent
import android.net.VpnService
import android.os.ParcelFileDescriptor
import android.util.Log

/**
 * cc-clash Android VPN host (Phase 1 stub).
 *
 * TUN-only data path: this [VpnService] establishes a TUN interface and hands
 * its file descriptor to the Rust core (`cc-platform-android` ->
 * `PlatformAdapter::open_tun` -> `TunHandle.raw`). The core reads/writes IP
 * packets on that fd. Outbound sockets the core opens are kept out of the VPN
 * routing loop via [protect], which the core reaches through
 * `PlatformAdapter::protect_socket`.
 *
 * Nothing here creates a real tunnel yet: the JNI bridge into the Rust core is
 * not wired (see ../../../../../NOTES.md). Methods show the intended shape and
 * the exact points where the fd crosses the JNI boundary.
 */
class CcVpnService : VpnService() {

    /** Retained so [onDestroy] can close it if the core has not taken ownership. */
    private var tunInterface: ParcelFileDescriptor? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        Log.i(TAG, "onStartCommand action=${intent?.action}")

        // TODO(jni): start the Rust core runtime (flutter_rust_bridge) and, when
        // it requests a TUN, call establish() below. In Phase 1 we only set up
        // the interface to prove the hand-off shape.
        val fd = establishTun()
        if (fd < 0) {
            Log.w(TAG, "establishTun() returned no fd; stopping")
            stopSelf()
            return START_NOT_STICKY
        }

        // TODO(jni): pass `fd` to the Rust core here, e.g.
        //   CcCoreBridge.openTun(fd, MTU)
        // which surfaces to `PlatformAdapter::open_tun` as `TunHandle.raw`.
        Log.i(TAG, "TUN fd ready for core hand-off: $fd")

        // Restart if the system kills us while a tunnel is active.
        return START_STICKY
    }

    /**
     * Build and establish the TUN interface, then DETACH and return its raw fd.
     *
     * `detachFd()` transfers ownership of the underlying descriptor out of the
     * [ParcelFileDescriptor]; the Rust core becomes responsible for closing it
     * (via `PlatformAdapter::close_tun`). Returns -1 if establishment fails.
     */
    private fun establishTun(): Int {
        val builder = Builder()
            .setSession(SESSION_NAME)
            .setMtu(MTU)
            // Minimal single-stack config; the real routing table / DNS / split
            // tunneling is driven by the core's profile in a later phase.
            .addAddress("10.0.0.2", 32)
            .addDnsServer("1.1.1.1")
            .addRoute("0.0.0.0", 0)

        val pfd: ParcelFileDescriptor = builder.establish() ?: return -1
        tunInterface = pfd

        // Detach: hand the fd to native code. After this the PFD no longer owns
        // it, so the core MUST close it via close_tun. Keep `tunInterface` only
        // as a Phase-1 safety net for onDestroy.
        return pfd.detachFd()
    }

    /**
     * Protect a socket from the VPN loop. The Rust core calls this (through JNI,
     * mapped from `PlatformAdapter::protect_socket`) for every outbound socket so
     * its traffic does not loop back into the TUN.
     *
     * [VpnService.protect] is inherited; this wrapper exists as the documented
     * JNI entry point.
     */
    fun protectSocket(fd: Int): Boolean {
        val ok = protect(fd)
        if (!ok) Log.w(TAG, "protect($fd) failed")
        return ok
    }

    override fun onDestroy() {
        // Safety net only: if the core already detached/closed the fd this is a
        // no-op. Normal teardown happens via `PlatformAdapter::close_tun`.
        tunInterface?.close()
        tunInterface = null
        super.onDestroy()
    }

    override fun onRevoke() {
        // The user or system revoked VPN consent. Tear down.
        Log.i(TAG, "VPN permission revoked; stopping")
        stopSelf()
        super.onRevoke()
    }

    companion object {
        private const val TAG = "CcVpnService"
        private const val SESSION_NAME = "cc-clash"
        private const val MTU = 1500
    }
}
