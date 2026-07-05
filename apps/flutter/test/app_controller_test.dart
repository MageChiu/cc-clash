/// App Shell contract test: load a profile through the bridge and observe the
/// runtime state machine fold into the unified [AppState] — the Dart-side mirror
/// of the Rust `core_conformance` suite. Runs against [MockCcBridge]; when the
/// native library is built it should pass unchanged against the real bridge.
library;

import 'package:cc_clash/core/ffi/mock_cc_bridge.dart';
import 'package:cc_clash/core/models/event.dart';
import 'package:cc_clash/core/models/profile.dart';
import 'package:cc_clash/core/state/app_controller.dart';
import 'package:flutter_test/flutter_test.dart';

Profile demo() {
  final now = DateTime.now().millisecondsSinceEpoch;
  return Profile(
    schemaVersion: profileSchemaVersion,
    meta: ProfileMeta(id: 'demo', name: 'Demo', createdAt: now, updatedAt: now, source: 'local'),
    sync: SyncMeta(rev: 0, updatedAt: now, deviceId: 'demo', origin: 'local'),
  );
}

void main() {
  test('lifecycle folds into unified state', () async {
    final controller = AppController(MockCcBridge());
    await controller.init(mock: true);

    final states = <RuntimeState>[];
    controller.stream.listen((s) => states.add(s.runtime));

    await controller.importProfile(demo());
    await controller.start();
    await controller.stop();
    await Future<void>.delayed(const Duration(milliseconds: 10));

    expect(controller.state.runtime, RuntimeState.idle);
    expect(states, containsAllInOrder([RuntimeState.running, RuntimeState.idle]));
    await controller.dispose();
  });

  test('diagnosis produces an ordered, terminal-terminated step list', () async {
    final controller = AppController(MockCcBridge());
    await controller.init(mock: true);
    await controller.importProfile(demo());
    await controller.runDiagnosis();
    await Future<void>.delayed(const Duration(milliseconds: 10));

    final steps = controller.state.diagnosisSteps;
    expect(steps, isNotEmpty);
    expect(steps.last.payload['terminal'], true);
    await controller.dispose();
  });
}
