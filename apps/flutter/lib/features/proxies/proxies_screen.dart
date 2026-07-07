/// Proxies screen (B3): proxy groups as cards, node grid with delay badges,
/// tap-to-select, and per-group batch latency test — the ClashX "代理" tab.
library;

import 'package:flutter/material.dart';

import '../../core/models/control.dart';
import '../../core/state/app_controller.dart';
import '../../core/util/format.dart';

class ProxiesScreen extends StatelessWidget {
  final AppState state;
  final AppController controller;
  const ProxiesScreen({super.key, required this.state, required this.controller});

  @override
  Widget build(BuildContext context) {
    final groups = state.proxies.groups;
    if (groups.isEmpty) {
      return const Center(child: Text('无代理组 — 请先加载配置并启动'));
    }
    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        Row(
          children: [
            Text('代理', style: Theme.of(context).textTheme.headlineSmall),
            const Spacer(),
            FilledButton.tonalIcon(
              onPressed: () => _testAll(groups),
              icon: const Icon(Icons.speed),
              label: const Text('全部测速'),
            ),
          ],
        ),
        const SizedBox(height: 12),
        for (final g in groups) _GroupCard(group: g, state: state, controller: controller),
      ],
    );
  }

  void _testAll(List<ProxyInfo> groups) {
    final names = <String>{};
    for (final g in groups) {
      names.addAll(g.all);
    }
    for (final n in names) {
      controller.testDelay(n);
    }
  }
}

class _GroupCard extends StatelessWidget {
  final ProxyInfo group;
  final AppState state;
  final AppController controller;
  const _GroupCard({required this.group, required this.state, required this.controller});

  @override
  Widget build(BuildContext context) {
    return Card(
      margin: const EdgeInsets.only(bottom: 16),
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Row(
              children: [
                Chip(
                  label: Text(group.type),
                  visualDensity: VisualDensity.compact,
                ),
                const SizedBox(width: 8),
                Text(group.name, style: Theme.of(context).textTheme.titleMedium),
                const Spacer(),
                Text('当前: ${group.now}', style: Theme.of(context).textTheme.bodySmall),
                IconButton(
                  tooltip: '测速本组',
                  icon: const Icon(Icons.speed, size: 20),
                  onPressed: () {
                    for (final m in group.all) {
                      controller.testDelay(m);
                    }
                  },
                ),
              ],
            ),
            const SizedBox(height: 12),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final member in group.all)
                  _NodeChip(
                    name: member,
                    selected: member == group.now,
                    delay: state.proxies[member]?.lastDelay,
                    // url-test groups auto-select; disable manual pick there.
                    onTap: group.type == 'Selector'
                        ? () => controller.selectNode(group.name, member)
                        : null,
                  ),
              ],
            ),
          ],
        ),
      ),
    );
  }
}

class _NodeChip extends StatelessWidget {
  final String name;
  final bool selected;
  final int? delay;
  final VoidCallback? onTap;
  const _NodeChip({required this.name, required this.selected, required this.delay, this.onTap});

  static const _colors = [Colors.green, Colors.orange, Colors.red];

  @override
  Widget build(BuildContext context) {
    final bucket = latencyBucket(delay);
    final scheme = Theme.of(context).colorScheme;
    return InkWell(
      onTap: onTap,
      borderRadius: BorderRadius.circular(8),
      child: Container(
        width: 150,
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 10),
        decoration: BoxDecoration(
          color: selected ? scheme.primaryContainer : scheme.surfaceContainerHighest,
          borderRadius: BorderRadius.circular(8),
          border: Border.all(
            color: selected ? scheme.primary : Colors.transparent,
            width: 1.5,
          ),
        ),
        child: Row(
          children: [
            Expanded(
              child: Text(
                name,
                overflow: TextOverflow.ellipsis,
                style: TextStyle(fontWeight: selected ? FontWeight.bold : FontWeight.normal),
              ),
            ),
            const SizedBox(width: 6),
            if (bucket != null)
              Text('${delay}ms', style: TextStyle(color: _colors[bucket], fontSize: 12))
            else
              const Text('—', style: TextStyle(color: Colors.grey, fontSize: 12)),
          ],
        ),
      ),
    );
  }
}
