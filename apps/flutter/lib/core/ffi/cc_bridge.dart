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

  // ---- Clash External Controller surface (JSON strings) ----

  /// All proxies and groups as JSON (`{"proxies": {name: ProxyInfo}}`).
  Future<String> proxies();

  /// Measure one proxy/group delay; returns `{"delay": ms}` JSON.
  Future<String> testDelay(String name, String testUrl, int timeoutMs);

  /// Live connections + totals as JSON (Clash `/connections` shape).
  Future<String> connections();

  /// Close one live connection by id.
  Future<void> closeConnection(String id);

  /// Close all live connections.
  Future<void> closeAllConnections();

  /// Current outbound mode as `{"mode":"rule|global|direct"}` JSON.
  Future<String> getMode();

  /// Set the outbound mode from `"rule"|"global"|"direct"`.
  Future<void> setMode(String mode);

  /// The active ruleset as JSON (`{"rules": [...]}`).
  Future<String> rules();

  /// Core version as JSON (`{"version": ..., "meta": ...}`).
  Future<String> version();

  // ---- Subscription import ----

  /// Parse raw subscription `content` into a canonical Profile JSON WITHOUT
  /// loading it (for preview / validation). Throws a JSON error on failure.
  Future<String> parseSubscription(String content, String source, String format);

  /// Parse + load raw subscription `content` into the core. Returns the
  /// canonical Profile JSON on success.
  Future<String> importSubscription(String content, String source, String format);
}
