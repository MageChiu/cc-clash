# Agent Roster & Charters

Each agent owns exactly one module directory and may not edit another agent's
directory. All agents depend on the frozen contracts in `cc-contracts`,
`cc-core-api`, `cc-platform-api` and must pass the shared contract tests in
`cc-contract-tests`. "Frozen output" = an interface that must not change shape
after Phase 1.

Legend: **Own** = directory the agent controls · **Consumes** = frozen surfaces
it depends on · **Frozen output** = what it publishes for others.

---

## Governance agents

### 1. System Architect Agent
- Own: `docs/`, `cc-core-api`, `cc-platform-api`
- Frozen output: Core API traits, Platform Adapter API traits, `ARCHITECTURE.md`.
- Duty: guard the freeze policy (§12). Approves any additive change to a frozen surface.

### 2. Schema & Contract Agent
- Own: `cc-contracts`, `contracts/schemas/`
- Frozen output: Profile / Event / Error schemas (Rust + JSON Schema), Sync contract, `SyncProvider` trait.
- Contract test: schema round-trip (Rust ↔ JSON), enum stability, error-domain uniqueness.

### 3. Monorepo & Build Agent
- Own: workspace `Cargo.toml`, `Makefile`/`justfile`, root `README.md`, toolchain pins.
- Frozen output: build entrypoints (`make build/test/lint`), crate graph rules.

---

## Core & data-plane agents

### 4. Core Runtime Agent
- Own: `cc-core`, `cc-runtime`
- Consumes: Core API, Platform Adapter API, all data-plane crates.
- Frozen output: `CoreHandle` implementation, runtime state machine (§8).
- Contract test: runtime state-machine invariants; Core API conformance.

### 5. Inbound Agent
- Own: `cc-inbound`
- Frozen output: `Inbound` trait (mixed/HTTP/SOCKS listener + TUN stack entry accepting an fd).
- Contract test: inbound accepts a connection/packet and yields a `Session` to the router.

### 6. Outbound Agent
- Own: `cc-outbound`
- Frozen output: `Outbound` trait + `OutboundKind` registry (direct, reject, ss, vmess, trojan, …).
- Contract test: `direct` + `reject` round-trip; dialing contract shape.

### 7. Subscription Compatibility Agent
- Own: `cc-subscription`
- Frozen output: `SubscriptionParser` trait producing a canonical `Profile`.
- Contract test: known subscription fixtures normalize to schema-valid Profiles.

### 8. Router Agent
- Own: `cc-router`
- Frozen output: `Router` trait, `Rule`/`Matcher`/`RuleSet` model.
- Contract test: rule precedence, default fallback, domain/ip/geo matcher shape.

### 9. DNS Agent
- Own: `cc-dns`
- Frozen output: `Resolver` trait, fake-ip pool contract, DoH/DoT config.
- Contract test: resolve returns records; fake-ip allocation is stable per host.

### 10. Health & Diagnosis Agent
- Own: `cc-health`, `cc-diagnosis`, `cc-telemetry`
- Frozen output: `HealthChecker`, `DiagnosisPipeline` (emits `DiagnosisStep` events), `Telemetry` sink (emits `TrafficStat`/`Log`).
- Contract test: health check emits `NodeHealth`; diagnosis emits an ordered step sequence ending in a verdict.

---

## Platform agents

### 11. Windows Platform Agent
- Own: `platform/windows`
- Frozen output: `cc-platform-api` impl (WinInet proxy + wintun TUN).
- Contract test: Platform Adapter conformance (against mock host).

### 12. macOS Platform Agent
- Own: `platform/macos`
- Frozen output: `cc-platform-api` impl (SystemConfiguration proxy + NEPacketTunnelProvider).

### 13. Android Platform Agent
- Own: `platform/android`
- Frozen output: `cc-platform-api` impl (`VpnService` + fd hand-off, `protect()` for sockets).

### 14. iOS Platform Agent
- Own: `platform/ios`
- Frozen output: `cc-platform-api` impl (NEPacketTunnelProvider Packet Tunnel extension + fd hand-off).

All four consume only Platform Adapter API + FFI. None may change the Core API.

---

## App & UX agents

### 15. Flutter App Shell Agent
- Own: `apps/flutter` (shell, DI, routing), `cc-ffi`
- Frozen output: FFI API surface, Dart state model, app bootstrap.
- Contract test: FFI round-trip (load mock profile → observe events in Dart).

### 16. Product UI Agent
- Own: `apps/flutter/lib/features/**` (screens, widgets).
- Consumes: Dart state model only. Never calls FFI directly.

### 17. UX Diagnosis Agent
- Own: `apps/flutter/lib/features/diagnosis/**`
- Consumes: `DiagnosisStep` events. Renders the diagnosis pipeline output.

---

## Platform-cross & quality agents

### 18. Sync Architecture Agent
- Own: `contracts/schemas/sync.schema.json`, `SyncProvider` design (impl deferred).
- Frozen output: Sync contract + `NoopSyncProvider`. Ensures Profile carries sync meta from day one.

### 19. QA Contract Agent
- Own: `cc-mock-core`, `cc-mock-platform`, `cc-contract-tests`
- Frozen output: reusable contract test suites any impl can be run through; the mocks.
- Duty: contract tests are the CI gate for all parallel work.

### 20. E2E Agent
- Own: `ci/e2e/`, Phase-3 end-to-end harness.
- Frozen output: the production-chain test (subscription → … → diagnosis).

### (Release) Release Agent
- Own: `ci/release/`, `ci/github/workflows/release.yml`.
- Frozen output: signing/notarization/store pipelines (stubbed until keys land), auto-update feed contract.

---

## Working rules

1. One directory, one owner. Cross-directory changes go through the owning agent.
2. Depend on frozen surfaces, never on another module's internals.
3. Ship real impl OR a mock/stub — but always the **final** interface shape.
4. No merge without green contract tests.
5. Every module documents its **known limitations** in its own `README.md`.
