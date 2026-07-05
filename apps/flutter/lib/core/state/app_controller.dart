/// The unified app state model (ARCHITECTURE.md §2; acceptance: "UI uses a
/// unified state model"). The Product UI reads only this; it never calls the
/// FFI directly. The controller consumes the event stream and the FFI facade.
library;

import 'dart:async';
import 'dart:convert';

import '../ffi/cc_bridge.dart';
import '../models/event.dart';
import '../models/profile.dart';

/// Immutable snapshot of everything the UI renders.
class AppState {
  final RuntimeState runtime;
  final String? activeProfileId;
  final List<CcEvent> recentEvents;
  final List<String> logLines;
  final List<CcEvent> diagnosisSteps;
  final Object? lastError;

  const AppState({
    this.runtime = RuntimeState.idle,
    this.activeProfileId,
    this.recentEvents = const [],
    this.logLines = const [],
    this.diagnosisSteps = const [],
    this.lastError,
  });

  AppState copyWith({
    RuntimeState? runtime,
    String? activeProfileId,
    List<CcEvent>? recentEvents,
    List<String>? logLines,
    List<CcEvent>? diagnosisSteps,
    Object? lastError,
  }) =>
      AppState(
        runtime: runtime ?? this.runtime,
        activeProfileId: activeProfileId ?? this.activeProfileId,
        recentEvents: recentEvents ?? this.recentEvents,
        logLines: logLines ?? this.logLines,
        diagnosisSteps: diagnosisSteps ?? this.diagnosisSteps,
        lastError: lastError,
      );
}

/// Drives the bridge and folds the event stream into [AppState]. Framework-
/// agnostic (no Flutter import) so it is unit-testable without a widget tree.
class AppController {
  final CcBridge _bridge;
  StreamSubscription<String>? _sub;
  AppState _state = const AppState();
  final _stateController = StreamController<AppState>.broadcast();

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
        _set(_state.copyWith(runtime: ev.asRuntimeState ?? _state.runtime, recentEvents: events));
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

  Future<void> importProfile(Profile profile) async {
    await _bridge.loadProfile(jsonEncode(profile.toJson()));
    _set(_state.copyWith(activeProfileId: profile.meta.id));
  }

  Future<void> start() => _bridge.start();
  Future<void> stop() => _bridge.stop();
  Future<void> select(String groupId, String member) => _bridge.select(groupId, member);

  Future<void> runDiagnosis() async {
    _set(_state.copyWith(diagnosisSteps: const []));
    await _bridge.runDiagnosis();
  }

  Future<void> dispose() async {
    await _sub?.cancel();
    await _stateController.close();
  }
}

extension _TakeLast<T> on List<T> {
  List<T> takeLast(int n) => length <= n ? this : sublist(length - n);
}
