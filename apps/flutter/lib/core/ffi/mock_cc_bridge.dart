/// A pure-Dart mock of [CcBridge] mirroring the behavior of `cc-mock-core`.
///
/// It drives the same runtime state machine and emits the same event shapes, so
/// the UI and widget tests behave identically to running against the real core.
/// This is the Phase-1 default until the native `cc-ffi` library is built by
/// the Flutter+Rust toolchain (not installed in this environment).
library;

import 'dart:async';

import 'cc_bridge.dart';

class MockCcBridge implements CcBridge {
  final _controller = StreamController<String>.broadcast();
  int _seq = 0;
  String? _profileId;
  String _state = 'idle';
  int _diag = 0;

  int get _now => DateTime.now().millisecondsSinceEpoch;

  void _emitState(String state) {
    _state = state;
    _seq += 1;
    _controller.add('{"seq":$_seq,"ts_ms":$_now,"kind":"runtime_state","payload":"$state"}');
  }

  @override
  Future<void> init({required bool mock}) async {}

  @override
  Future<void> loadProfile(String profileJson) async {
    _emitState('loading');
    // naive id extraction to keep the mock dependency-free
    final match = RegExp('"id"\\s*:\\s*"([^"]+)"').firstMatch(profileJson);
    _profileId = match?.group(1) ?? 'unknown';
    _emitState('ready');
  }

  @override
  Future<void> start() async {
    if (_profileId == null) {
      throw StateError('no profile loaded');
    }
    _emitState('starting');
    _emitState('running');
  }

  @override
  Future<void> stop() async {
    _emitState('stopping');
    _emitState('idle');
  }

  @override
  Future<void> select(String groupId, String member) async {}

  @override
  Future<String> status() async =>
      '{"state":"$_state","profile_id":${_profileId == null ? 'null' : '"$_profileId"'},"selections":[],"last_seq":$_seq}';

  @override
  Stream<String> events() => _controller.stream;

  @override
  Future<String> runDiagnosis() async {
    _diag += 1;
    final session = 'mock-diag-$_diag';
    const steps = ['profile_loaded', 'inbound_listening', 'outbound_dials'];
    for (var i = 0; i < steps.length; i++) {
      _seq += 1;
      _controller.add(
          '{"seq":$_seq,"ts_ms":$_now,"kind":"diagnosis_step","payload":{"session_id":"$session","index":$i,"name":"${steps[i]}","ok":true,"terminal":false}}');
    }
    _seq += 1;
    _controller.add(
        '{"seq":$_seq,"ts_ms":$_now,"kind":"diagnosis_step","payload":{"session_id":"$session","index":${steps.length},"name":"verdict","ok":true,"detail":"mock ok","terminal":true}}');
    return session;
  }

  void dispose() => _controller.close();
}
