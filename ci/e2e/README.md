# End-to-end harness (E2E Agent) — Phase 3

The first complete production chain is exercised here:

```
subscription import → Profile generation → Core load → UI display →
node select → Runtime start → Inbound accepts → Router decides →
Outbound forwards → Platform sets proxy/VPN → Telemetry events →
Diagnosis output
```

## Phase 1 status

The chain's contract is already testable end-to-end at the Rust layer today via
the contract tests (`rust/crates/cc-contract-tests`): mock/real core over the
mock platform drives the full runtime state machine and diagnosis stream.

This directory holds the Phase-3 cross-process harness that additionally drives
the **Flutter UI** and a **real platform adapter**. It is a placeholder until:

- the native `cc-ffi` library is built (needs Flutter+Rust toolchain), and
- at least one real platform adapter is wired (starting with desktop system
  proxy on the host OS of the CI runner).

## Planned layout

```
ci/e2e/
  scenarios/subscription_to_diagnosis.md   # the golden-path script
  driver/                                  # integration_test driver (Flutter)
  fixtures/                                # sample subscriptions & expected Profiles
```

No throwaway simplification: the harness asserts the *final* chain, wired
incrementally as real implementations land behind the frozen contracts.
