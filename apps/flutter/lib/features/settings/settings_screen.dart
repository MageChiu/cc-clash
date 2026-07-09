/// Settings screen (B7): read-only view of the runtime knobs plus a diagnosis
/// trigger — the ClashX "设置" tab. Editable settings (port/allow-lan/theme)
/// will bind to a settings intent once the profile settings surface is exposed
/// over the FFI; for now this shows current values and the diagnosis output.
library;

import 'package:flutter/material.dart';

import '../../core/state/app_controller.dart';

class SettingsScreen extends StatelessWidget {
  final AppState state;
  final AppController controller;
  const SettingsScreen({super.key, required this.state, required this.controller});

  @override
  Widget build(BuildContext context) {
    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        Text('设置', style: Theme.of(context).textTheme.headlineSmall),
        const SizedBox(height: 16),
        Card(
          child: Column(
            children: [
              ListTile(
                leading: const Icon(Icons.dns),
                title: const Text('混合入站端口'),
                trailing: const Text('7890'),
              ),
              const Divider(height: 1),
              ListTile(
                leading: const Icon(Icons.lan),
                title: const Text('允许局域网连接'),
                trailing: const Text('关闭'),
              ),
              const Divider(height: 1),
              ListTile(
                leading: const Icon(Icons.speed),
                title: const Text('测速 URL'),
                trailing: const Text('gstatic/generate_204'),
              ),
              const Divider(height: 1),
              ListTile(
                leading: const Icon(Icons.info_outline),
                title: const Text('内核版本'),
                trailing: Text(state.version?.version ?? '—'),
              ),
            ],
          ),
        ),
        const SizedBox(height: 16),
        Text('诊断', style: Theme.of(context).textTheme.titleMedium),
        const SizedBox(height: 8),
        FilledButton.tonalIcon(
          onPressed: controller.runDiagnosis,
          icon: const Icon(Icons.health_and_safety),
          label: const Text('运行诊断'),
        ),
        const SizedBox(height: 12),
        for (final step in state.diagnosisSteps)
          ListTile(
            dense: true,
            leading: Icon(
              (step.payload['ok'] as bool? ?? false) ? Icons.check_circle : Icons.error,
              color: (step.payload['ok'] as bool? ?? false) ? Colors.green : Colors.red,
            ),
            title: Text(step.payload['name']?.toString() ?? ''),
            subtitle: step.payload['detail'] != null ? Text(step.payload['detail'].toString()) : null,
          ),
      ],
    );
  }
}
