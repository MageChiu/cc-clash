# cc-clash

Cross-platform Clash-like proxy / VPN client. **One Rust core, one Flutter UI,
four OS integrations** (Windows 11, macOS, Android, iOS). Built to final shape
from day one — no throwaway MVP, no temporary config model, no desktop-only
assumptions.

> Status: **Phase 1 complete** — architecture frozen, full four-platform
> engineering skeleton in place, contracts enforced by tests. See
> [docs/PHASE1_STATUS.md](docs/PHASE1_STATUS.md).

## Repository map

```
docs/                     architecture spec (FROZEN) + agent roster + status
  ARCHITECTURE.md         single source of truth: 12 frozen decisions
  agents/ROSTER.md        20 agents, owned dirs, contract-test duties
contracts/schemas/        generated JSON Schema for Profile/Event/Error/Sync

rust/                     Cargo workspace (17 crates)
  crates/cc-contracts     Profile/Event/Error/Sync schemas (root of graph)
  crates/cc-core-api      FROZEN Core API traits (control plane)
  crates/cc-platform-api  FROZEN Platform Adapter API traits
  crates/cc-core          Core API implementation (state machine, orchestration)
  crates/cc-runtime       event bus, seq ordering, guarded state cell
  crates/cc-inbound       inbound listeners + TUN stack entry
  crates/cc-outbound      outbound protocol adapters + registry
  crates/cc-subscription  subscription → canonical Profile
  crates/cc-router        rule engine
  crates/cc-dns           resolver + fake-ip pool
  crates/cc-health        node health checks
  crates/cc-diagnosis     diagnosis pipeline (ordered steps → verdict)
  crates/cc-telemetry     log + traffic stats → events
  crates/cc-ffi           FROZEN FFI boundary (wraps Core API for Flutter)
  crates/cc-mock-core     Mock Core (implements Core API)
  crates/cc-mock-platform Mock Platform (implements Platform Adapter API)
  crates/cc-contract-tests reusable conformance suites (the CI gate)

apps/flutter/             single Flutter codebase, 4 targets
  lib/core/models         Dart mirrors of the frozen schemas
  lib/core/ffi            CcBridge facade (frozen) + MockCcBridge
  lib/core/state          AppController + AppState (unified state model)
  lib/features/**         screens (dashboard live; others consume same state)

platform/windows          WinInet system proxy + wintun TUN
platform/macos            SystemConfiguration proxy + NEPacketTunnelProvider
platform/android          VpnService (TUN-only) + fd hand-off
platform/ios              NEPacketTunnelProvider Packet Tunnel extension

ci/                       release pipeline + auto-update feed contract + e2e
.github/workflows/        CI (rust gate blocking; flutter/native non-blocking)
```

## Quick start

```
make build            # build the Rust workspace
make test             # all Rust tests, including the contract suite
make contract-tests   # just the conformance gate
make lint fmt-check   # clippy (deny warnings) + fmt check
make schemas          # regenerate contracts/schemas from cc-contracts
```

Flutter (needs the Flutter SDK, not required for the Rust gate):

```
cd apps/flutter && flutter pub get && flutter test
```

## The three frozen surfaces

Adding a platform or feature must not change these (freeze policy:
[ARCHITECTURE.md §12](docs/ARCHITECTURE.md)):

1. **Core API** (`cc-core-api`) — control plane the UI drives.
2. **Platform Adapter API** (`cc-platform-api`) — what the core asks the OS to do.
3. **FFI API** (`cc-ffi`) — the exact functions crossing into Dart.

Plus the canonical schemas (Profile / Event / Error / Sync) in `cc-contracts`.
Conformance is enforced by `cc-contract-tests`; CI blocks on it.

## Phases

- **Phase 1 (done):** freeze contracts, full 4-platform tree, mocks, contract
  tests, CI skeleton. Rust workspace builds and `cargo test` is green.
- **Phase 2:** every agent implements its module for real + mock + tests +
  documented limitations. Contracts unchanged.
- **Phase 3:** first end-to-end production chain (subscription → … → diagnosis).
