/// Dart mirror of the frozen `cc-contracts` Event schema (ARCHITECTURE.md §6).
///
/// Kept in lockstep with `rust/crates/cc-contracts/src/event.rs`. Events arrive
/// from the FFI as JSON strings on a stream; [CcEvent.fromJson] parses them.
library;

import 'error.dart';

enum RuntimeState {
  idle,
  loading,
  ready,
  starting,
  running,
  stopping,
  faulted;

  static RuntimeState fromString(String s) =>
      RuntimeState.values.firstWhere((v) => v.name == s, orElse: () => RuntimeState.idle);
}

enum EventKind {
  runtimeState,
  nodeHealth,
  trafficStat,
  log,
  connectionOpened,
  connectionClosed,
  diagnosisStep,
  platformNetworkChange,
  error,
}

/// The frozen event envelope. `seq` is strictly increasing per stream.
class CcEvent {
  final int seq;
  final int tsMs;
  final EventKind kind;
  final Map<String, dynamic> payload;

  const CcEvent({required this.seq, required this.tsMs, required this.kind, required this.payload});

  /// The Rust side flattens `kind`/`payload` into the envelope via serde. The
  /// discriminant field is `kind` (snake_case) with data under `payload`.
  factory CcEvent.fromJson(Map<String, dynamic> json) {
    final kindStr = json['kind'] as String;
    return CcEvent(
      seq: json['seq'] as int,
      tsMs: json['ts_ms'] as int,
      kind: _kindFromString(kindStr),
      payload: json['payload'] is Map<String, dynamic>
          ? json['payload'] as Map<String, dynamic>
          : <String, dynamic>{'value': json['payload']},
    );
  }

  static EventKind _kindFromString(String s) {
    switch (s) {
      case 'runtime_state':
        return EventKind.runtimeState;
      case 'node_health':
        return EventKind.nodeHealth;
      case 'traffic_stat':
        return EventKind.trafficStat;
      case 'log':
        return EventKind.log;
      case 'connection_opened':
        return EventKind.connectionOpened;
      case 'connection_closed':
        return EventKind.connectionClosed;
      case 'diagnosis_step':
        return EventKind.diagnosisStep;
      case 'platform_network_change':
        return EventKind.platformNetworkChange;
      case 'error':
        return EventKind.error;
      default:
        return EventKind.log;
    }
  }

  /// Typed accessors for the common payloads.
  RuntimeState? get asRuntimeState =>
      kind == EventKind.runtimeState ? RuntimeState.fromString(payload['value'] as String) : null;

  CcError? get asError =>
      kind == EventKind.error ? CcError.fromJson(payload) : null;
}
