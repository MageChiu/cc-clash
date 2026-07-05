# Native Windows dependencies

This directory holds notes (and, later, bundled binaries / import stubs) for the
native Windows pieces `cc-platform-windows` depends on.

## wintun.dll (TUN data path)

- **Source.** Official WireGuard wintun release
  (<https://www.wintun.net/>). Ship the DLL that matches the app's target
  architecture — `amd64/wintun.dll` for `x86_64-pc-windows-msvc`
  (`arm64/wintun.dll` for `aarch64`).
- **Bundling.** `wintun.dll` must sit next to the app executable (same folder as
  the Flutter `.exe`) so it is found via the default DLL search path. The Flutter
  Windows build should copy it into the runner output; the release installer must
  include it.
- **Usage.** Loaded at runtime; the crate calls `WintunCreateAdapter` /
  `WintunStartSession` on `open_tun` and `WintunEndSession` /
  `WintunCloseAdapter` on `close_tun`. Creating an adapter requires
  administrator / driver-install privileges.
- **Do NOT commit the DLL to git.** Fetch it in CI / build tooling and verify its
  signature/checksum. This folder documents the contract only.

## WinInet system proxy (registry keys)

The system-proxy data path uses WinInet + the **per-user** Internet Settings.
Relevant registry location (HKCU, current user only — no admin needed):

```
HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Internet Settings
  ProxyEnable   (REG_DWORD)  1 = on, 0 = off
  ProxyServer   (REG_SZ)     "host:port"  or per-scheme
                             "http=host:port;https=host:port;socks=host:port"
  ProxyOverride (REG_SZ)     bypass list, e.g. "localhost;127.*;<local>"
```

After changing these, the app must notify WinInet so live processes pick up the
change:

```
InternetSetOption(NULL, INTERNET_OPTION_PROXY, &proxy_info, size)  // process-wide push
InternetSetOption(NULL, INTERNET_OPTION_SETTINGS_CHANGED, NULL, 0)
InternetSetOption(NULL, INTERNET_OPTION_REFRESH, NULL, 0)
```

`clear_system_proxy` must restore the prior `ProxyEnable` / `ProxyServer`
values (capture them before first enabling) and re-send the notifications.

## Phase 1 status

No binaries are bundled and no registry writes happen yet. The crate is a
structural stub; this file documents the intended native contract only.
