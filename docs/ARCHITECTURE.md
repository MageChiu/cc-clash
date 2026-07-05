# cc-clash — System Architecture (FROZEN)

Status: **Phase 1 — architecture freeze**. This document is the single source of
truth. Contracts declared here are frozen: adding a platform or a feature must
not change them. Changes require a version bump and a migration note (see
[Versioning](#12-versioning--freeze-policy)).

Cross-platform Clash-like proxy / VPN client. One Rust core, one Flutter UI,
four OS integrations. Built to final shape from day one — no throwaway MVP, no
temporary config model, no desktop-only assumptions.

---

## 1. Frozen decisions

| # | Decision | Choice | Why it is hard to change later |
|---|----------|--------|--------------------------------|
| D1 | Core language | Rust, single workspace | Whole data path + control plane |
| D2 | UI | Flutter, one codebase, 4 targets | Shared state model |
| D3 | Core↔UI boundary | `flutter_rust_bridge` (frbv2) over a hand-frozen API | Codegen must wrap a stable trait |
| D4 | Core deployment | In-process with the platform host; control plane over FFI | Determines threading + fd ownership |
| D5 | Data path | System-Proxy **and** TUN on desktop; TUN fd from VpnService / PacketTunnel on mobile | Inbound + Platform APIs must express both |
| D6 | Config model | One canonical `Profile` schema, versioned | Everything reads/writes it |
| D7 | Eventing | One append-only `Event` stream, typed | UI + telemetry + diagnosis consume it |
| D8 | Errors | One `Error` taxonomy with stable codes | Cross-language, cross-FFI |
| D9 | Sync | Contract reserved from day one, impl deferred | Profile carries sync metadata now |
| D10 | Verification | Every module has contract tests against frozen APIs | Gate for parallel agent work |

---

## 2. Layering

```
+------------------------------------------------------------------+
|  Flutter App (apps/flutter)                                      |
|   Product UI · App Shell · State Model · UX Diagnosis            |
+----------------------------- FFI (frb) --------------------------+
|  rust/crates/cc-ffi        (thin, generated bindings + glue)     |
+------------------------------------------------------------------+
|  CONTROL PLANE            |            DATA PLANE                 |
|  cc-core-api (traits)     |  cc-runtime (engine)                 |
|  cc-core (impl)           |   inbound · outbound · router · dns  |
|                           |   health · diagnosis · telemetry     |
+------------------------------------------------------------------+
|  cc-platform-api (traits)     cc-contracts (schemas + types)     |
+--------------------------- Platform Adapters --------------------+
|  windows · macos(NetExt) · android(VpnService) · ios(PacketTun)  |
+------------------------------------------------------------------+
```

Three frozen API surfaces:

- **Core API** (`cc-core-api`) — control plane the UI drives: load profile,
  start/stop runtime, select node/group, query state, subscribe to events.
- **Platform Adapter API** (`cc-platform-api`) — what the core asks the OS to
  do: set/clear system proxy, provide a TUN fd, report network changes, protect
  sockets. Implemented per OS.
- **FFI API** (`cc-ffi`) — the exact set of functions/streams crossing into
  Dart. Wraps Core API only; never leaks internal types.

Dependencies point downward only. `cc-contracts` has no dependency on any
other cc crate and is the root of the graph.

---

## 3. Rust workspace (`rust/`)

Each crate is owned by exactly one agent (see `docs/agents/`).

| Crate | Layer | Owner agent | Purpose |
|-------|-------|-------------|---------|
| `cc-contracts` | contracts | Schema & Contract | Profile/Event/Error/Sync types + JSON Schema export |
| `cc-core-api` | control | System Architect | Core API traits (frozen) |
| `cc-platform-api` | platform | System Architect | Platform Adapter API traits (frozen) |
| `cc-core` | control | Core Runtime | Core API implementation, orchestration |
| `cc-runtime` | data | Core Runtime | Engine lifecycle, task supervision |
| `cc-inbound` | data | Inbound | Mixed/HTTP/SOCKS listeners + TUN stack entry |
| `cc-outbound` | data | Outbound | Protocol adapters (direct, reject, ss, vmess, trojan…) |
| `cc-subscription` | data | Subscription Compat | Parse/normalize subscriptions → Profile |
| `cc-router` | data | Router | Rule engine, matchers, RuleSet |
| `cc-dns` | data | DNS | Resolver, fake-ip, DoH/DoT |
| `cc-health` | data | Health & Diagnosis | Latency/health checks |
| `cc-diagnosis` | data | Health & Diagnosis | Connectivity diagnosis pipeline |
| `cc-telemetry` | data | Health & Diagnosis | Log + traffic stats → Event stream |
| `cc-ffi` | ffi | Flutter App Shell | frb boundary wrapping Core API |
| `cc-mock-core` | test | QA Contract | Mock Core impl of Core API |
| `cc-mock-platform` | test | QA Contract | Mock Platform impl of Platform Adapter API |
| `cc-contract-tests` | test | QA Contract | Reusable contract test suites |

Naming, edition (2021), MSRV (1.89), lint config are workspace-wide and frozen.

---

## 4. Platform modules (`platform/`)

Created day one, all four. Each hosts the Rust core and implements
`cc-platform-api` in native code.

| Dir | OS integration | Data path |
|-----|----------------|-----------|
| `platform/windows` | WinInet system proxy + `wintun` TUN | proxy or TUN |
| `platform/macos` | SystemConfiguration proxy + NEPacketTunnelProvider | proxy or NetExt |
| `platform/android` | `VpnService` + `ParcelFileDescriptor` | TUN fd → core |
| `platform/ios` | `NEPacketTunnelProvider` (Packet Tunnel extension) | TUN fd → core |

Android VpnService and iOS Packet Tunnel extension exist in the tree from
Phase 1 as buildable stubs, so mobile onboarding never forces a core rewrite.

---

## 5. Profile schema (D6)

Canonical config. Versioned (`schema_version`). Subscriptions normalize INTO
this; the runtime only ever reads this. Full JSON Schema in
`contracts/schemas/profile.schema.json`; Rust types in `cc-contracts`.

Top-level shape (frozen keys):

```
Profile {
  schema_version: u32,
  meta: { id, name, created_at, updated_at, source },
  sync: SyncMeta,                 // reserved, D9
  nodes: [Node],
  groups: [ProxyGroup],
  rules: [Rule],
  dns: DnsConfig,
  inbounds: [InboundConfig],
  settings: GeneralSettings,
}
```

---

## 6. Event schema (D7)

Single append-only, typed, monotonically-sequenced stream. Every subsystem
emits; UI/telemetry/diagnosis consume. Frozen envelope:

```
Event { seq: u64, ts_ms: u64, kind: EventKind, payload }
EventKind ∈ { RuntimeState, NodeHealth, TrafficStat, Log,
              ConnectionOpened, ConnectionClosed, DiagnosisStep,
              PlatformNetworkChange, Error }
```

Invariants (contract-tested): `seq` strictly increasing; `RuntimeState`
transitions follow the runtime state machine (§8); every `Error` payload
carries a code from the Error taxonomy.

---

## 7. Error schema (D8)

Stable numeric domains, never reused/renumbered:

```
1xxx Config/Profile   2xxx Subscription   3xxx Runtime/Core
4xxx Inbound          5xxx Outbound       6xxx Router
7xxx DNS              8xxx Platform       9xxx FFI/Bridge
```

`Error { code: u32, domain, message, retriable: bool, cause? }`. FFI maps every
error to this; Dart mirrors the taxonomy.

---

## 8. Runtime state machine

```
Idle → Loading → Ready → Starting → Running → Stopping → Idle
                                  ↘ Faulted ↗
```

Emitted as `RuntimeState` events. The Core API exposes only these transitions;
platforms and UI never invent states.

---

## 9. Data path (D5)

- **Desktop system-proxy mode:** `cc-inbound` opens a mixed HTTP/SOCKS listener;
  platform adapter points OS system proxy at it.
- **TUN / VPN mode (all platforms):** platform adapter hands a TUN file
  descriptor to the core; `cc-inbound` runs the TUN stack; packets flow
  inbound → router → outbound.
- Selection is per-Profile (`settings.mode`), not per-platform. The Platform
  Adapter API can express both everywhere.

---

## 10. Sync contract (D9)

Deferred implementation, reserved now. `Profile.sync` carries `rev`,
`updated_at`, `device_id`, `origin`. `SyncProvider` trait defined in
`cc-contracts` with a `NoopSyncProvider`. No schema change needed when a real
provider lands.

---

## 11. Phased delivery

- **Phase 1 (this):** freeze contracts, full 4-platform tree, mocks, contract
  tests, CI skeleton. Rust workspace compiles and `cargo test` is green.
- **Phase 2:** every agent implements its module for real + mock + tests +
  documented limitations. Contracts unchanged.
- **Phase 3:** first end-to-end production chain: subscription import → Profile
  → Core load → UI → node select → runtime start → inbound → router → outbound
  → platform proxy/VPN → telemetry → diagnosis.

Each phase ships a production slice of the final architecture, not a simpler one.

---

## 12. Versioning & freeze policy

- Schemas carry `schema_version`; Rust API crates carry semver.
- A frozen surface (`cc-core-api`, `cc-platform-api`, `cc-contracts`, FFI) may
  gain **additive, optional** members without a major bump. Removing/renaming/
  reordering requires a major bump + `docs/MIGRATIONS.md` entry + schema
  migration.
- Contract tests are the enforcement mechanism; CI blocks on them.
