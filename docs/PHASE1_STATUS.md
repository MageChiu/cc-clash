# Phase 1 status & known limitations

Honest accounting of what is **real**, **stubbed (final interface)**, and
**unverified in this environment**. Phase 1's goal was to freeze the final
architecture and stand up the complete four-platform engineering skeleton — not
to ship a simplified product.

## Environment note

The build machine has **Rust 1.89 + git**, but **no Flutter/Dart SDK, no
Android SDK/NDK, no Xcode, no Windows toolchain**. Therefore:

- The **Rust workspace is fully verified**: it builds, `cargo test` is green
  (17 contract tests), clippy is clean (deny-warnings), rustfmt is clean.
- The **four platform adapter crates compile** on the host against the frozen
  `PlatformAdapter` trait (`cc-platform-macos` also runs 3 unit tests green;
  its `#[cfg(target_os="macos")]` bodies are active here). This proves each
  native stub conforms to the frozen API — only the real OS syscalls are
  deferred.
- The **Swift/Kotlin/Win32 native code and the Flutter app** are final-shaped
  and reviewed but not machine-compiled here (no Xcode/Gradle/Flutter SDK).
  Each module says so in its own README.

## What is REAL (verified)

| Area | Detail |
|------|--------|
| Contracts | Profile/Event/Error/Sync schemas + JSON Schema export, no drift |
| Core API | `CoreApi` trait frozen; `cc-core` implements it; state machine enforced |
| Platform Adapter API | `PlatformAdapter` trait frozen; expresses both data paths |
| Runtime | event bus with strict `seq` ordering; guarded state cell rejects illegal transitions |
| Router | domain/suffix/keyword matching + mandatory `Match` fallback |
| DNS | deterministic fake-ip pool (stable per host) |
| Diagnosis | ordered step pipeline terminating in a verdict |
| Outbound | `reject` (real); registry for ss/vmess/trojan (final shape) |
| Mocks | `cc-mock-core`, `cc-mock-platform` pass the shared conformance suites |
| Contract tests | mock core, real core over mock platform, both platform variants |
| CI | Rust gate (build/test/clippy/fmt/schema-drift) is blocking |

## What is STUBBED (final interface, body deferred to Phase 2)

| Module | Stubbed behavior |
|--------|------------------|
| `cc-inbound` | trait + Session/TunEntry types; no real listeners yet |
| `cc-outbound` | ss/vmess/trojan registered, not yet dialing |
| `cc-subscription` | passthrough parser; real clash/base64/sip008 decoding pending |
| `cc-dns` | no real DoH/DoT upstream yet |
| `cc-health` | fixed-latency stub instead of real probes |
| `cc-ffi` | frozen `pub fn` surface; frb codegen not run (needs Flutter) |
| `platform/windows` | WinInet + wintun calls are TODOs; capabilities honest |
| `platform/macos` | SystemConfiguration + NEPacketTunnelProvider stubs |
| `platform/android` | VpnService establishes-nothing stub; fd hand-off marked |
| `platform/ios` | NEPacketTunnelProvider stub; static-lib link pending |
| Flutter feature screens | dashboard live; profiles/nodes/rules/logs/settings are placeholders on the same state model |

## What is UNVERIFIED here (needs the missing toolchains)

- Flutter app compilation and `flutter test` (structure + tests written).
- Native platform crate compilation (`#[cfg(target_os = …)]` bodies).
- frb Dart binding generation.
- Any real network data path.

## Acceptance criteria — self-check

| Criterion | Status |
|-----------|--------|
| Project structure is the final four-end structure | ✅ all four `platform/*` + Flutter present |
| Core API does not change as platforms are added | ✅ frozen in `cc-core-api`, guarded by freeze policy |
| UI uses a unified state model | ✅ `AppController`/`AppState`, UI never calls FFI directly |
| Windows/macOS/Android/iOS all have platform modules | ✅ four native adapter crates + extensions |
| Android VpnService & iOS Packet Tunnel present from day one | ✅ `platform/android/vpnservice`, `platform/ios/PacketTunnel` |
| Config-sync interface reserved from day one | ✅ `SyncMeta` in every Profile + `SyncProvider`/`NoopSyncProvider` |
| Every agent's output verifiable by contract test | ✅ Rust: 17 tests; Dart: app-shell tests; platforms: conformance suite ready to run when compiled |
| Future work is additive within the architecture | ✅ freeze policy + additive-only versioning |

## Next (Phase 2 entry points)

Each agent fills its stubbed body behind the frozen trait; no contract changes.
Priority chain for Phase 3: real `cc-inbound` mixed listener → `cc-outbound`
direct dialer → desktop `platform/*` system-proxy → wire `RealCcBridge`.
