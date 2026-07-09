/// Logs screen (B6): a live log stream with a level filter — the ClashX "日志"
/// tab. Log lines are folded into [AppState.logLines] by the controller.
library;

import 'package:flutter/material.dart';

import '../../core/state/app_controller.dart';

class LogsScreen extends StatefulWidget {
  final AppState state;
  const LogsScreen({super.key, required this.state});

  @override
  State<LogsScreen> createState() => _LogsScreenState();
}

class _LogsScreenState extends State<LogsScreen> {
  String _level = 'all';

  bool _match(String line) {
    if (_level == 'all') return true;
    return line.toLowerCase().contains('[$_level]');
  }

  @override
  Widget build(BuildContext context) {
    final lines = widget.state.logLines.where(_match).toList();
    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 20, 20, 8),
          child: Row(
            children: [
              Text('日志', style: Theme.of(context).textTheme.headlineSmall),
              const Spacer(),
              DropdownButton<String>(
                value: _level,
                items: const [
                  DropdownMenuItem(value: 'all', child: Text('全部')),
                  DropdownMenuItem(value: 'error', child: Text('error')),
                  DropdownMenuItem(value: 'warn', child: Text('warn')),
                  DropdownMenuItem(value: 'info', child: Text('info')),
                  DropdownMenuItem(value: 'debug', child: Text('debug')),
                ],
                onChanged: (v) => setState(() => _level = v ?? 'all'),
              ),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: lines.isEmpty
              ? const Center(child: Text('暂无日志'))
              : ListView.builder(
                  padding: const EdgeInsets.all(12),
                  itemCount: lines.length,
                  itemBuilder: (_, i) => Text(
                    lines[lines.length - 1 - i],
                    style: const TextStyle(fontFamily: 'monospace', fontSize: 12),
                  ),
                ),
        ),
      ],
    );
  }
}
