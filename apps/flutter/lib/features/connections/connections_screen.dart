/// Connections screen (B4): the live connection table with per-row and
/// bulk kill, plus a host/rule filter — the ClashX "连接" tab.
library;

import 'package:flutter/material.dart';

import '../../core/models/control.dart';
import '../../core/state/app_controller.dart';
import '../../core/util/format.dart';

class ConnectionsScreen extends StatefulWidget {
  final AppState state;
  final AppController controller;
  const ConnectionsScreen({super.key, required this.state, required this.controller});

  @override
  State<ConnectionsScreen> createState() => _ConnectionsScreenState();
}

class _ConnectionsScreenState extends State<ConnectionsScreen> {
  String _filter = '';

  @override
  Widget build(BuildContext context) {
    final snap = widget.state.connections;
    final conns = snap.connections.where((c) {
      if (_filter.isEmpty) return true;
      final f = _filter.toLowerCase();
      return c.metadata.host.toLowerCase().contains(f) ||
          c.rule.toLowerCase().contains(f) ||
          c.outbound.toLowerCase().contains(f);
    }).toList();

    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 20, 20, 8),
          child: Row(
            children: [
              Text('连接', style: Theme.of(context).textTheme.headlineSmall),
              const SizedBox(width: 16),
              Text('总上传 ${formatBytes(snap.uploadTotal)} · 总下载 ${formatBytes(snap.downloadTotal)}',
                  style: Theme.of(context).textTheme.bodySmall),
              const Spacer(),
              SizedBox(
                width: 200,
                child: TextField(
                  decoration: const InputDecoration(
                    isDense: true,
                    prefixIcon: Icon(Icons.search, size: 18),
                    hintText: '过滤 host/规则/节点',
                    border: OutlineInputBorder(),
                  ),
                  onChanged: (v) => setState(() => _filter = v),
                ),
              ),
              const SizedBox(width: 12),
              OutlinedButton.icon(
                onPressed: conns.isEmpty ? null : widget.controller.closeAllConnections,
                icon: const Icon(Icons.block),
                label: const Text('全部断开'),
              ),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: conns.isEmpty
              ? const Center(child: Text('暂无活动连接'))
              : ListView.separated(
                  itemCount: conns.length,
                  separatorBuilder: (_, __) => const Divider(height: 1),
                  itemBuilder: (_, i) => _ConnRow(
                    conn: conns[i],
                    onKill: () => widget.controller.closeConnection(conns[i].id),
                  ),
                ),
        ),
      ],
    );
  }
}

class _ConnRow extends StatelessWidget {
  final Connection conn;
  final VoidCallback onKill;
  const _ConnRow({required this.conn, required this.onKill});

  @override
  Widget build(BuildContext context) {
    final m = conn.metadata;
    return ListTile(
      dense: true,
      title: Text(m.target, maxLines: 1, overflow: TextOverflow.ellipsis),
      subtitle: Text(
        '${m.sourceIp}:${m.sourcePort} · ${conn.rule}'
        '${conn.rulePayload.isNotEmpty ? '(${conn.rulePayload})' : ''} · ${conn.chains.join(' → ')}',
        maxLines: 1,
        overflow: TextOverflow.ellipsis,
      ),
      trailing: Row(
        mainAxisSize: MainAxisSize.min,
        children: [
          Column(
            crossAxisAlignment: CrossAxisAlignment.end,
            mainAxisAlignment: MainAxisAlignment.center,
            children: [
              Text('↑ ${formatBytes(conn.upload)}', style: const TextStyle(fontSize: 12, color: Colors.blue)),
              Text('↓ ${formatBytes(conn.download)}', style: const TextStyle(fontSize: 12, color: Colors.green)),
            ],
          ),
          IconButton(
            tooltip: '断开',
            icon: const Icon(Icons.close, size: 18),
            onPressed: onKill,
          ),
        ],
      ),
    );
  }
}
