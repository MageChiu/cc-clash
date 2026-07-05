/// Frozen FFI facade (ARCHITECTURE.md §2, D3).
///
/// This abstract interface mirrors the exact set of functions exposed by
/// `rust/crates/cc-ffi`. `flutter_rust_bridge` generates a concrete binding
/// (`generated/` — produced by the Rust+Flutter toolchain, absent in this
/// environment). A [MockCcBridge] lets the UI and widget tests run without the
/// native library. The Product UI never touches this directly — it goes through
/// the state layer.
library;

/// The frozen bridge surface. Every method maps 1:1 to a `pub fn` in cc-ffi.
abstract interface class CcBridge {
  /// Bind the bridge to a core implementation ("real" or "mock").
  Future<void> init({required bool mock});

  /// Load a profile from its JSON string.
  Future<void> loadProfile(String profileJson);

  Future<void> start();
  Future<void> stop();
  Future<void> select(String groupId, String member);

  /// Status snapshot as JSON.
  Future<String> status();

  /// The event stream (JSON strings). Backed by cc_subscribe + cc_next_event.
  Stream<String> events();

  /// Trigger diagnosis, returning the session id.
  Future<String> runDiagnosis();
}
