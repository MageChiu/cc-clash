/// Dashboard screen (Product UI Agent). Reads only the unified [AppState] and
/// issues intents through [AppController]; it never calls the FFI directly.
/// Phase-1 scope: runtime status, start/stop, and a diagnosis trigger. Richer
/// screens (profiles, nodes, rules, logs, settings) live under their own
/// feature directories and consume the same state model.
library;

import 'package:flutter/material.dart';

import '../../core/models/event.dart';
import '../../core/models/profile.dart';
import '../../core/state/app_controller.dart';

class DashboardScreen extends StatefulWidget {
  final AppController controller;
  const DashboardScreen({super.key, required this.controller});

  @override
  State<DashboardScreen> createState() => _DashboardScreenState();
}

class _DashboardScreenState extends State<DashboardScreen> {
  late AppState _state = widget.controller.state;

  @override
  void initState() {
    super.initState();
    widget.controller.stream.listen((s) {
      if (mounted) setState(() => _state = s);
    });
  }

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

  @override
  Widget build(BuildContext context) {
    final running = _state.runtime == RuntimeState.running;
    return Scaffold(
      appBar: AppBar(title: const Text('cc-clash')),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Text('Runtime: ${_state.runtime.name}', style: Theme.of(context).textTheme.titleLarge),
            Text('Profile: ${_state.activeProfileId ?? '—'}'),
            const SizedBox(height: 16),
            Wrap(
              spacing: 12,
              children: [
                FilledButton(
                  onPressed: () => widget.controller.importProfile(_demoProfile()),
                  child: const Text('Load demo profile'),
                ),
                FilledButton(
                  onPressed: running ? null : widget.controller.start,
                  child: const Text('Start'),
                ),
                OutlinedButton(
                  onPressed: running ? widget.controller.stop : null,
                  child: const Text('Stop'),
                ),
                OutlinedButton(
                  onPressed: widget.controller.runDiagnosis,
                  child: const Text('Run diagnosis'),
                ),
              ],
            ),
            const SizedBox(height: 24),
            Text('Diagnosis', style: Theme.of(context).textTheme.titleMedium),
            Expanded(
              child: ListView(
                children: _state.diagnosisSteps
                    .map((e) => ListTile(
                          dense: true,
                          leading: Icon(
                            (e.payload['ok'] as bool? ?? false) ? Icons.check_circle : Icons.error,
                            color: (e.payload['ok'] as bool? ?? false) ? Colors.green : Colors.red,
                          ),
                          title: Text(e.payload['name']?.toString() ?? ''),
                          subtitle: e.payload['detail'] != null ? Text(e.payload['detail'].toString()) : null,
                        ))
                    .toList(),
              ),
            ),
          ],
        ),
      ),
    );
  }
}
