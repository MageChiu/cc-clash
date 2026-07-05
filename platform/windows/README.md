# cc-platform-windows

Windows 11 host implementation of the **frozen Platform Adapter API**
(`rust/crates/cc-platform-api`). This crate is the OS-specific bridge the
cc-clash Rust core drives to install a system proxy, open a TUN device, and
report network state on Windows.

## Role in the system

The core (`cc-core` and friends) never talks to Win32 directly. Instead it
calls the frozen `PlatformAdapter` trait; on Windows that trait is implemented
by `WindowsPlatform` in this crate. The core stays OS-agnostic and this crate
owns every Windows syscall.

```
Flutter (Windows 11 app)
        │  flutter_rust_bridge (in-process FFI)
        ▼
   cc-ffi ──► cc-core ──► PlatformAdapter (frozen trait)
                                 │
                                 ▼
                    cc-platform-windows  (this crate)
                       ├── WinInet system proxy
                       └── wintun TUN device
```

Errors surfaced from this crate use the **Platform** domain, numeric range
**8000–8999** (`cc_contracts::ErrorDomain::Platform`).

## Two data paths (frozen decision D5)

Windows advertises BOTH data paths via `capabilities()`:

1. **System proxy (WinInet / registry).** `set_system_proxy` / `clear_system_proxy`
   drive `InternetSetOption` with `INTERNET_OPTION_PROXY` /
   `INTERNET_OPTION_SETTINGS_CHANGED` / `INTERNET_OPTION_REFRESH`, backed by the
   per-user WinInet registry keys (see `native/NOTES.md`). `cover_https` controls
   whether HTTPS/SOCKS share the same endpoint.
2. **TUN (wintun).** `open_tun` / `close_tun` create and tear down a wintun
   adapter and session via `wintun.dll`. The returned `TunHandle.raw` carries the
   wintun session `HANDLE` as an `i64`.

`protect_socket` is a no-op on Windows (there is no VpnService-style routing loop
to protect from); `socket_protect` capability is reported `false`.

## How it plugs into the Rust core (FFI)

- The core links `PlatformAdapter` in-process; no separate IPC.
- The Flutter app reaches the core through `cc-ffi` + flutter_rust_bridge.
- This crate is constructed by the Windows host wiring and handed to the core as
  a `Box<dyn PlatformAdapter>` (wiring lands with the Windows entrypoint).

## Build prerequisites

- **Visual Studio 2022** with the "Desktop development with C++" workload
  (MSVC toolchain + Windows 11 SDK).
- **Rust** stable, `x86_64-pc-windows-msvc` target, edition 2021, rust 1.89+.
- **wintun.dll** from the official WireGuard wintun release, bundled next to the
  app executable. See `native/NOTES.md` for bundling and architecture notes.
- Building the real (non-stub) bodies will add the `windows` /
  `windows-sys` crate and a wintun binding.

## Workspace status

This crate is intentionally **standalone** — it is NOT a member of the
`rust/` Cargo workspace yet. It depends on `cc-platform-api` and `cc-contracts`
by relative path. It will be wired into the workspace (or a Windows-only
workspace) when the **Windows CI runner** lands so cross-platform `cargo` runs on
non-Windows hosts stay green.

## Known limitations (Phase 1)

Everything here is a **structural stub**. There are **no real syscalls yet**:

- `set_system_proxy` / `clear_system_proxy` do NOT touch WinInet or the registry;
  they return `Ok(())` with `TODO` markers.
- `open_tun` returns a **placeholder** `TunHandle` (`raw = 0`, synthetic name);
  no wintun adapter is created. `close_tun` is a no-op.
- `network_state` returns an optimistic hardcoded `available = true` state; it
  does not query `IPHLPAPI` / NLM.
- `protect_socket` is a no-op (correct final behavior, but not exercised).
- `#[cfg(target_os = "windows")]` blocks are placeholders for the real Win32
  calls; portable stub bodies keep the crate syntactically complete on any host.
- Not compiled/tested here (no Windows toolchain in this environment).
