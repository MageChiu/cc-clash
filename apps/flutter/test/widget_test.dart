/// Smoke test: the dashboard shell mounts and shows the navigation rail with
/// the six ClashX-style tabs, driven by the mock bridge.
library;

import 'package:cc_clash/core/ffi/mock_cc_bridge.dart';
import 'package:cc_clash/core/state/app_controller.dart';
import 'package:cc_clash/features/shell/dashboard_shell.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';

void main() {
  testWidgets('dashboard shell renders navigation tabs', (tester) async {
    final controller = AppController(MockCcBridge());
    await controller.init(mock: true);

    await tester.pumpWidget(MaterialApp(home: DashboardShell(controller: controller)));
    await tester.pump();

    expect(find.text('概览'), findsOneWidget);
    expect(find.text('代理'), findsOneWidget);
    expect(find.text('配置'), findsOneWidget);
    expect(find.text('连接'), findsOneWidget);
    expect(find.text('规则'), findsOneWidget);
    expect(find.text('日志'), findsOneWidget);
    expect(find.text('设置'), findsOneWidget);

    await controller.dispose();
  });
}
