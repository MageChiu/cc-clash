# flutter_rust_bridge integration

This directory holds the `flutter_rust_bridge` (frbv2) codegen configuration and
outputs that wire `apps/flutter` to `rust/crates/cc-ffi`.

## What lives here (once codegen runs)

- `frb.yaml` (below) — points the generator at `../../rust/crates/cc-ffi`.
- Generated Dart bindings → `apps/flutter/lib/core/ffi/generated/`.
- Generated Rust glue → `rust/crates/cc-ffi/src/frb_generated.rs`.

## Why it is not generated here

`flutter_rust_bridge_codegen` requires the Flutter SDK + Dart, which are not
installed in this environment. The FFI *surface* is already frozen in
`rust/crates/cc-ffi/src/lib.rs` and mirrored by the `CcBridge` facade, so
codegen only produces mechanical glue — it cannot change the contract.

## Running codegen (on a machine with the toolchain)

```
dart pub global activate flutter_rust_bridge_codegen
flutter_rust_bridge_codegen generate
```

Then set `main.dart` to construct `RealCcBridge()` instead of `MockCcBridge()`.
