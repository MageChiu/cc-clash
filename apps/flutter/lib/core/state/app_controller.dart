/// The unified app state model (ARCHITECTURE.md §2; acceptance: "UI uses a
/// unified state model"). The Product UI reads only this; it never calls the
/// FFI directly. The controller consumes the event stream and the FFI facade,
/// and polls the Clash control surface (proxies/connections/rules) on a timer.
library;

import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../ffi/cc_bridge.dart';
import '../models/control.dart';
import '../models/event.dart';
import '../models/profile.dart';
import '../models/subscription.dart';

/// A single sampled point of the traffic chart (bytes/sec).
class TrafficPoint {
  final int up;
  final int down;
  const TrafficPoint(this.up, this.down);
}

/// Immutable snapshot of everything the UI renders.
class AppState {
  final RuntimeState runtime;
  final String? activeProfileId;
  final List<CcEvent> recentEvents;
  final List<String> logLines;
  final List<CcEvent> diagnosisSteps;
  final Object? lastError;

  // Clash control-plane view.
  final OutboundMode mode;
  final ProxiesResponse proxies;
  final ConnectionsSnapshot connections;
  final List<RuleInfo> rules;
  final VersionInfo? version;

  // Rolling traffic history for the overview chart (most recent last).
  final List<TrafficPoint> traffic;
  final int upBps;
  final int downBps;

  // Managed subscriptions (Config tab).
  final List<Subscription> subscriptions;

  const AppState({
    this.runtime = RuntimeState.idle,
    this.activeProfileId,
    this.recentEvents = const [],
    this.logLines = const [],
    this.diagnosisSteps = const [],
    this.lastError,
    this.mode = OutboundMode.rule,
    this.proxies = const ProxiesResponse(proxies: {}),
    this.connections = const ConnectionsSnapshot(),
    this.rules = const [],
    this.version,
    this.traffic = const [],
    this.upBps = 0,
    this.downBps = 0,
    this.subscriptions = const [],
  });

  bool get isRunning => runtime == RuntimeState.running;

  AppState copyWith({
    RuntimeState? runtime,
    String? activeProfileId,
    List<CcEvent>? recentEvents,
    List<String>? logLines,
    List<CcEvent>? diagnosisSteps,
    Object? lastError,
    OutboundMode? mode,
    ProxiesResponse? proxies,
    ConnectionsSnapshot? connections,
    List<RuleInfo>? rules,
    VersionInfo? version,
    List<TrafficPoint>? traffic,
    int? upBps,
    int? downBps,
    List<Subscription>? subscriptions,
  }) =>
      AppState(
        runtime: runtime ?? this.runtime,
        activeProfileId: activeProfileId ?? this.activeProfileId,
        recentEvents: recentEvents ?? this.recentEvents,
        logLines: logLines ?? this.logLines,
        diagnosisSteps: diagnosisSteps ?? this.diagnosisSteps,
        lastError: lastError,
        mode: mode ?? this.mode,
        proxies: proxies ?? this.proxies,
        connections: connections ?? this.connections,
        rules: rules ?? this.rules,
        version: version ?? this.version,
        traffic: traffic ?? this.traffic,
        upBps: upBps ?? this.upBps,
        downBps: downBps ?? this.downBps,
        subscriptions: subscriptions ?? this.subscriptions,
      );
}

/// Drives the bridge and folds the event stream into [AppState]. Framework-
/// agnostic (no Flutter import) so it is unit-testable without a widget tree.
class AppController {
  final CcBridge _bridge;
  StreamSubscription<String>? _sub;
  Timer? _poll;
  AppState _state = const AppState();
  final _stateController = StreamController<AppState>.broadcast();

  static const int _maxTrafficPoints = 60;

  AppController(this._bridge);

  AppState get state => _state;
  Stream<AppState> get stream => _stateController.stream;

  void _set(AppState next) {
    _state = next;
    _stateController.add(next);
  }

  Future<void> init({required bool mock}) async {
    await _bridge.init(mock: mock);
    _sub = _bridge.events().listen(_onRawEvent);
    // One-time version fetch; ignore failures (mock/real both provide it).
    try {
      final v = VersionInfo.fromJson(
          jsonDecode(await _bridge.version()) as Map<String, dynamic>);
      _set(_state.copyWith(version: v));
    } catch (_) {}
  }

  void _onRawEvent(String raw) {
    final CcEvent ev;
    try {
      ev = CcEvent.fromJson(jsonDecode(raw) as Map<String, dynamic>);
    } catch (_) {
      return; // malformed event: ignore rather than crash the UI loop
    }
    final events = [..._state.recentEvents, ev].takeLast(200);
    switch (ev.kind) {
      case EventKind.runtimeState:
        final rs = ev.asRuntimeState ?? _state.runtime;
        _set(_state.copyWith(runtime: rs, recentEvents: events));
        // Start/stop polling with the runtime.
        if (rs == RuntimeState.running) {
          _startPolling();
        } else if (rs == RuntimeState.idle || rs == RuntimeState.faulted) {
          _stopPolling();
        }
      case EventKind.trafficStat:
        final t = TrafficStat.fromJson(ev.payload);
        final pts = [..._state.traffic, TrafficPoint(t.upBps, t.downBps)]
            .takeLast(_maxTrafficPoints);
        _set(_state.copyWith(
          traffic: pts,
          upBps: t.upBps,
          downBps: t.downBps,
          recentEvents: events,
        ));
      case EventKind.log:
        final line = '[${ev.payload['level']}] ${ev.payload['target']}: ${ev.payload['message']}';
        _set(_state.copyWith(logLines: [..._state.logLines, line].takeLast(500), recentEvents: events));
      case EventKind.diagnosisStep:
        _set(_state.copyWith(diagnosisSteps: [..._state.diagnosisSteps, ev], recentEvents: events));
      case EventKind.error:
        _set(_state.copyWith(lastError: ev.asError, recentEvents: events));
      default:
        _set(_state.copyWith(recentEvents: events));
    }
  }

  // ---- Intents ----

  Future<void> importProfile(Profile profile) async {
    await _bridge.loadProfile(jsonEncode(profile.toJson()));
    _set(_state.copyWith(activeProfileId: profile.meta.id));
    await refreshProxies();
    await refreshRules();
  }

  // ---- Subscription management (Config tab) ----

  /// Add a remote subscription by URL: fetch, parse+load, and record it active.
  Future<void> addSubscriptionUrl(String name, String url, {String format = 'auto'}) async {
    final content = await _fetchUrl(url);
    final count = await _importContent(content, url, format);
    final sub = Subscription(
      name: name.isEmpty ? url : name,
      source: url,
      format: format,
      updatedAt: DateTime.now().millisecondsSinceEpoch,
      nodeCount: count,
      active: true,
    );
    _upsertSubscription(sub, makeActive: true);
    await refreshProxies();
    await refreshRules();
  }

  /// Import a subscription from raw content (e.g. a dropped YAML file).
  Future<void> addSubscriptionContent(String name, String content, {String format = 'auto'}) async {
    final count = await _importContent(content, name, format);
    final sub = Subscription(
      name: name,
      source: name,
      format: format,
      updatedAt: DateTime.now().millisecondsSinceEpoch,
      nodeCount: count,
      active: true,
    );
    _upsertSubscription(sub, makeActive: true);
    await refreshProxies();
    await refreshRules();
  }

  /// Re-fetch a remote subscription and reload it.
  Future<void> updateSubscription(Subscription sub) async {
    if (!sub.isRemote) return;
    final content = await _fetchUrl(sub.source);
    final count = await _importContent(content, sub.source, sub.format);
    _upsertSubscription(
      sub.copyWith(updatedAt: DateTime.now().millisecondsSinceEpoch, nodeCount: count, active: true),
      makeActive: true,
    );
    await refreshProxies();
    await refreshRules();
  }

  void deleteSubscription(Subscription sub) {
    _set(_state.copyWith(
      subscriptions: _state.subscriptions.where((s) => s.source != sub.source).toList(),
    ));
  }

  /// Parse+load content through the bridge; returns the parsed node count.
  Future<int> _importContent(String content, String source, String format) async {
    final json = await _bridge.importSubscription(content, source, format);
    final map = jsonDecode(json) as Map<String, dynamic>;
    final nodes = (map['nodes'] as List?)?.length ?? 0;
    final id = (map['meta'] as Map<String, dynamic>?)?['id'] as String?;
    _set(_state.copyWith(activeProfileId: id ?? source));
    return nodes;
  }

  void _upsertSubscription(Subscription sub, {bool makeActive = false}) {
    final list = [
      for (final s in _state.subscriptions)
        if (s.source != sub.source) (makeActive ? s.copyWith(active: false) : s),
    ]..add(sub);
    _set(_state.copyWith(subscriptions: list));
  }

  Future<String> _fetchUrl(String url) async {
    final client = HttpClient();
    try {
      final req = await client.getUrl(Uri.parse(url));
      req.headers.set('User-Agent', 'cc-clash');
      final resp = await req.close();
      if (resp.statusCode >= 400) {
        throw HttpException('subscription fetch failed: HTTP ${resp.statusCode}', uri: Uri.parse(url));
      }
      return await resp.transform(utf8.decoder).join();
    } finally {
      client.close(force: true);
    }
  }

  Future<void> start() => _bridge.start();
  Future<void> stop() => _bridge.stop();

  Future<void> selectNode(String groupId, String member) async {
    await _bridge.select(groupId, member);
    await refreshProxies();
  }

  Future<void> setMode(OutboundMode mode) async {
    await _bridge.setMode(mode.wire);
    _set(_state.copyWith(mode: mode));
  }

  /// Measure one proxy/group delay and refresh the proxy view with the result.
  Future<int> testDelay(String name,
      {String url = 'http://www.gstatic.com/generate_204', int timeoutMs = 5000}) async {
    try {
      final resp = jsonDecode(await _bridge.testDelay(name, url, timeoutMs))
          as Map<String, dynamic>;
      await refreshProxies();
      return (resp['delay'] as num?)?.toInt() ?? 0;
    } catch (_) {
      return 0;
    }
  }

  Future<void> closeConnection(String id) async {
    await _bridge.closeConnection(id);
    await refreshConnections();
  }

  Future<void> closeAllConnections() async {
    await _bridge.closeAllConnections();
    await refreshConnections();
  }

  Future<void> runDiagnosis() async {
    _set(_state.copyWith(diagnosisSteps: const []));
    await _bridge.runDiagnosis();
  }

  // ---- Control-plane refreshers ----

  Future<void> refreshProxies() async {
    try {
      final p = ProxiesResponse.fromJson(
          jsonDecode(await _bridge.proxies()) as Map<String, dynamic>);
      _set(_state.copyWith(proxies: p));
    } catch (_) {}
  }

  Future<void> refreshConnections() async {
    try {
      final c = ConnectionsSnapshot.fromJson(
          jsonDecode(await _bridge.connections()) as Map<String, dynamic>);
      _set(_state.copyWith(connections: c));
    } catch (_) {}
  }

  Future<void> refreshRules() async {
    try {
      final j = jsonDecode(await _bridge.rules()) as Map<String, dynamic>;
      final list = (j['rules'] as List?)
              ?.map((e) => RuleInfo.fromJson(e as Map<String, dynamic>))
              .toList() ??
          const <RuleInfo>[];
      _set(_state.copyWith(rules: list));
    } catch (_) {}
  }

  Future<void> refreshMode() async {
    try {
      final j = jsonDecode(await _bridge.getMode()) as Map<String, dynamic>;
      _set(_state.copyWith(mode: OutboundMode.fromString(j['mode'] as String? ?? 'rule')));
    } catch (_) {}
  }

  void _startPolling() {
    _poll?.cancel();
    // Pull proxies/rules/mode once, then poll connections on a cadence.
    refreshMode();
    refreshProxies();
    refreshRules();
    _poll = Timer.periodic(const Duration(seconds: 1), (_) => refreshConnections());
  }

  void _stopPolling() {
    _poll?.cancel();
    _poll = null;
  }

  Future<void> dispose() async {
    _stopPolling();
    await _sub?.cancel();
    await _stateController.close();
  }
}

extension _TakeLast<T> on List<T> {
  List<T> takeLast(int n) => length <= n ? this : sublist(length - n);
}
