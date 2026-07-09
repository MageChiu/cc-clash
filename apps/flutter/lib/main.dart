/// App bootstrap (Flutter App Shell Agent). Wires the FFI bridge and the unified
/// state model, then hands off to the feature screens. In Phase 1 the app binds
/// to [MockCcBridge] by default (the native `cc-ffi` library is built by the
/// Flutter+Rust toolchain, not installed in this environment). Swapping to the
/// real bridge is a one-line change once codegen has run.
library;

import 'package:flutter/material.dart';

import 'core/ffi/cc_bridge.dart';
import 'core/ffi/mock_cc_bridge.dart';
import 'core/state/app_controller.dart';
import 'features/shell/dashboard_shell.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();

  // Phase 1: mock bridge. Phase 2+: `RealCcBridge()` from the generated frb code.
  final CcBridge bridge = MockCcBridge();
  final controller = AppController(bridge);
  await controller.init(mock: true);

  runApp(CcClashApp(controller: controller));
}

class CcClashApp extends StatelessWidget {
  final AppController controller;
  const CcClashApp({super.key, required this.controller});

  @override
  Widget build(BuildContext context) {
    return MaterialApp(
      title: 'cc-clash',
      theme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true),
      darkTheme: ThemeData(colorSchemeSeed: Colors.indigo, useMaterial3: true, brightness: Brightness.dark),
      home: DashboardShell(controller: controller),
    );
  }
}
