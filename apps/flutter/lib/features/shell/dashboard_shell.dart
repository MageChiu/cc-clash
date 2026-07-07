/// Dashboard shell (Product UI Agent): a ClashX/Yacd-style layout with a left
/// navigation rail routing to the six feature screens. It owns the single
/// [AppState] subscription and passes state + controller down to each screen so
/// screens stay stateless-ish and never touch the FFI directly.
library;

import 'package:flutter/material.dart';

import '../../core/models/event.dart';
import '../../core/models/profile.dart';
import '../../core/state/app_controller.dart';
import '../config/config_screen.dart';
import '../connections/connections_screen.dart';
import '../logs/logs_screen.dart';
import '../overview/overview_screen.dart';
import '../proxies/proxies_screen.dart';
import '../rules/rules_screen.dart';
import '../settings/settings_screen.dart';

class DashboardShell extends StatefulWidget {
  final AppController controller;
  const DashboardShell({super.key, required this.controller});

  @override
  State<DashboardShell> createState() => _DashboardShellState();
}

class _DashboardShellState extends State<DashboardShell> {
  late AppState _state = widget.controller.state;
  int _index = 0;

  @override
  void initState() {
    super.initState();
    widget.controller.stream.listen((s) {
      if (mounted) setState(() => _state = s);
    });
  }

  static const _dests = [
    (icon: Icons.dashboard_outlined, selected: Icons.dashboard, label: '概览'),
    (icon: Icons.hub_outlined, selected: Icons.hub, label: '代理'),
    (icon: Icons.tune_outlined, selected: Icons.tune, label: '配置'),
    (icon: Icons.swap_horiz_outlined, selected: Icons.swap_horiz, label: '连接'),
    (icon: Icons.rule_outlined, selected: Icons.rule, label: '规则'),
    (icon: Icons.article_outlined, selected: Icons.article, label: '日志'),
    (icon: Icons.settings_outlined, selected: Icons.settings, label: '设置'),
  ];

  @override
  Widget build(BuildContext context) {
    final c = widget.controller;
    final body = switch (_index) {
      0 => OverviewScreen(state: _state, controller: c),
      1 => ProxiesScreen(state: _state, controller: c),
      2 => ConfigScreen(state: _state, controller: c),
      3 => ConnectionsScreen(state: _state, controller: c),
      4 => RulesScreen(state: _state, controller: c),
      5 => LogsScreen(state: _state),
      _ => SettingsScreen(state: _state, controller: c),
    };

    return Scaffold(
      body: Row(
        children: [
          NavigationRail(
            selectedIndex: _index,
            onDestinationSelected: (i) => setState(() => _index = i),
            labelType: NavigationRailLabelType.all,
            leading: _RailHeader(state: _state, controller: c),
            destinations: [
              for (final d in _dests)
                NavigationRailDestination(
                  icon: Icon(d.icon),
                  selectedIcon: Icon(d.selected),
                  label: Text(d.label),
                ),
            ],
          ),
          const VerticalDivider(width: 1),
          Expanded(child: body),
        ],
      ),
    );
  }
}

/// Rail header: app title, a running indicator, and the master start/stop.
class _RailHeader extends StatelessWidget {
  final AppState state;
  final AppController controller;
  const _RailHeader({required this.state, required this.controller});

  @override
  Widget build(BuildContext context) {
    final running = state.isRunning;
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 12, horizontal: 8),
      child: Column(
        children: [
          const Icon(Icons.bolt, size: 28),
          const SizedBox(height: 4),
          Text('cc-clash', style: Theme.of(context).textTheme.labelLarge),
          const SizedBox(height: 12),
          IconButton.filled(
            tooltip: running ? '停止' : '启动',
            onPressed: () async {
              if (running) {
                await controller.stop();
              } else {
                // Load a demo profile if none is active yet, then start.
                if (state.activeProfileId == null) {
                  await controller.importProfile(_demoProfile());
                }
                await controller.start();
              }
            },
            icon: Icon(running ? Icons.stop : Icons.play_arrow),
          ),
          const SizedBox(height: 6),
          _StatusDot(runtime: state.runtime),
        ],
      ),
    );
  }
}

class _StatusDot extends StatelessWidget {
  final RuntimeState runtime;
  const _StatusDot({required this.runtime});

  @override
  Widget build(BuildContext context) {
    final (color, label) = switch (runtime) {
      RuntimeState.running => (Colors.green, '运行中'),
      RuntimeState.starting || RuntimeState.loading || RuntimeState.stopping => (Colors.orange, '…'),
      RuntimeState.faulted => (Colors.red, '故障'),
      _ => (Colors.grey, '空闲'),
    };
    return Column(
      children: [
        Icon(Icons.circle, size: 10, color: color),
        Text(label, style: Theme.of(context).textTheme.labelSmall),
      ],
    );
  }
}

/// A minimal demo profile so the shell's play button works out of the box.
Profile _demoProfile() {
  final now = DateTime.now().millisecondsSinceEpoch;
  return Profile(
    schemaVersion: profileSchemaVersion,
    meta: ProfileMeta(id: 'demo', name: 'Demo', createdAt: now, updatedAt: now, source: 'local'),
    sync: SyncMeta(rev: 0, updatedAt: now, deviceId: 'demo', origin: 'local'),
    rules: const [
      {'kind': 'match', 'value': '', 'target': 'DIRECT'}
    ],
    inbounds: const [
      {'mixed': {'listen': '127.0.0.1', 'port': 7890}}
    ],
  );
}
