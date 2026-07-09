/// Rules screen (B5): the active ruleset with a type/payload/proxy list and a
/// search filter — the ClashX "规则" tab.
library;

import 'package:flutter/material.dart';

import '../../core/state/app_controller.dart';

class RulesScreen extends StatefulWidget {
  final AppState state;
  final AppController controller;
  const RulesScreen({super.key, required this.state, required this.controller});

  @override
  State<RulesScreen> createState() => _RulesScreenState();
}

class _RulesScreenState extends State<RulesScreen> {
  String _filter = '';

  @override
  Widget build(BuildContext context) {
    final rules = widget.state.rules.where((r) {
      if (_filter.isEmpty) return true;
      final f = _filter.toLowerCase();
      return r.type.toLowerCase().contains(f) ||
          r.payload.toLowerCase().contains(f) ||
          r.proxy.toLowerCase().contains(f);
    }).toList();

    return Column(
      children: [
        Padding(
          padding: const EdgeInsets.fromLTRB(20, 20, 20, 8),
          child: Row(
            children: [
              Text('规则', style: Theme.of(context).textTheme.headlineSmall),
              const SizedBox(width: 12),
              Text('${widget.state.rules.length} 条', style: Theme.of(context).textTheme.bodySmall),
              const Spacer(),
              SizedBox(
                width: 220,
                child: TextField(
                  decoration: const InputDecoration(
                    isDense: true,
                    prefixIcon: Icon(Icons.search, size: 18),
                    hintText: '搜索规则',
                    border: OutlineInputBorder(),
                  ),
                  onChanged: (v) => setState(() => _filter = v),
                ),
              ),
            ],
          ),
        ),
        const Divider(height: 1),
        Expanded(
          child: rules.isEmpty
              ? const Center(child: Text('暂无规则'))
              : ListView.separated(
                  itemCount: rules.length,
                  separatorBuilder: (_, __) => const Divider(height: 1),
                  itemBuilder: (_, i) {
                    final r = rules[i];
                    return ListTile(
                      dense: true,
                      leading: Chip(
                        label: Text(r.type, style: const TextStyle(fontSize: 11)),
                        visualDensity: VisualDensity.compact,
                      ),
                      title: Text(r.payload.isEmpty ? '(默认)' : r.payload),
                      trailing: Text(r.proxy, style: Theme.of(context).textTheme.labelMedium),
                    );
                  },
                ),
        ),
      ],
    );
  }
}
