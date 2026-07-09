/// Config screen (C2): subscription management — add by URL, paste raw YAML/
/// base64, update, delete, and see node counts — the ClashX "配置" tab.
library;

import 'package:flutter/material.dart';

import '../../core/models/subscription.dart';
import '../../core/state/app_controller.dart';

class ConfigScreen extends StatelessWidget {
  final AppState state;
  final AppController controller;
  const ConfigScreen({super.key, required this.state, required this.controller});

  @override
  Widget build(BuildContext context) {
    final subs = state.subscriptions;
    return Scaffold(
      body: ListView(
        padding: const EdgeInsets.all(20),
        children: [
          Row(
            children: [
              Text('配置', style: Theme.of(context).textTheme.headlineSmall),
              const Spacer(),
              OutlinedButton.icon(
                onPressed: () => _pasteDialog(context),
                icon: const Icon(Icons.content_paste),
                label: const Text('粘贴配置'),
              ),
              const SizedBox(width: 8),
              FilledButton.icon(
                onPressed: () => _addUrlDialog(context),
                icon: const Icon(Icons.add_link),
                label: const Text('添加订阅'),
              ),
            ],
          ),
          const SizedBox(height: 12),
          if (subs.isEmpty)
            const Card(
              child: Padding(
                padding: EdgeInsets.all(24),
                child: Center(child: Text('还没有订阅 — 点击「添加订阅」导入一个 URL，或「粘贴配置」导入 YAML')),
              ),
            )
          else
            for (final s in subs) _SubCard(sub: s, controller: controller),
        ],
      ),
    );
  }

  Future<void> _addUrlDialog(BuildContext context) async {
    final nameCtrl = TextEditingController();
    final urlCtrl = TextEditingController();
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('添加订阅'),
        content: Column(
          mainAxisSize: MainAxisSize.min,
          children: [
            TextField(controller: nameCtrl, decoration: const InputDecoration(labelText: '名称 (可选)')),
            TextField(controller: urlCtrl, decoration: const InputDecoration(labelText: '订阅 URL')),
          ],
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: const Text('取消')),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: const Text('导入')),
        ],
      ),
    );
    if (ok != true || urlCtrl.text.trim().isEmpty) return;
    await _run(context, () => controller.addSubscriptionUrl(nameCtrl.text.trim(), urlCtrl.text.trim()));
  }

  Future<void> _pasteDialog(BuildContext context) async {
    final nameCtrl = TextEditingController(text: 'local');
    final contentCtrl = TextEditingController();
    final ok = await showDialog<bool>(
      context: context,
      builder: (ctx) => AlertDialog(
        title: const Text('粘贴配置'),
        content: SizedBox(
          width: 460,
          child: Column(
            mainAxisSize: MainAxisSize.min,
            children: [
              TextField(controller: nameCtrl, decoration: const InputDecoration(labelText: '名称')),
              const SizedBox(height: 8),
              TextField(
                controller: contentCtrl,
                maxLines: 10,
                decoration: const InputDecoration(
                  labelText: 'Clash YAML / Base64 / ss:// 列表',
                  border: OutlineInputBorder(),
                  alignLabelWithHint: true,
                ),
              ),
            ],
          ),
        ),
        actions: [
          TextButton(onPressed: () => Navigator.pop(ctx, false), child: const Text('取消')),
          FilledButton(onPressed: () => Navigator.pop(ctx, true), child: const Text('导入')),
        ],
      ),
    );
    if (ok != true || contentCtrl.text.trim().isEmpty) return;
    await _run(
      context,
      () => controller.addSubscriptionContent(nameCtrl.text.trim(), contentCtrl.text),
    );
  }

  /// Run an async import and surface success/precise error via SnackBar.
  Future<void> _run(BuildContext context, Future<void> Function() op) async {
    final messenger = ScaffoldMessenger.of(context);
    try {
      await op();
      messenger.showSnackBar(const SnackBar(content: Text('导入成功')));
    } catch (e) {
      messenger.showSnackBar(SnackBar(content: Text('导入失败: $e')));
    }
  }
}

class _SubCard extends StatelessWidget {
  final Subscription sub;
  final AppController controller;
  const _SubCard({required this.sub, required this.controller});

  @override
  Widget build(BuildContext context) {
    final updated = sub.updatedAt == 0
        ? '从未更新'
        : DateTime.fromMillisecondsSinceEpoch(sub.updatedAt).toLocal().toString().split('.').first;
    return Card(
      margin: const EdgeInsets.only(bottom: 12),
      child: ListTile(
        leading: Icon(sub.active ? Icons.check_circle : Icons.circle_outlined,
            color: sub.active ? Colors.green : Colors.grey),
        title: Text(sub.name),
        subtitle: Text('${sub.isRemote ? sub.source : '本地'} · ${sub.nodeCount} 节点 · $updated'),
        trailing: Row(
          mainAxisSize: MainAxisSize.min,
          children: [
            if (sub.isRemote)
              IconButton(
                tooltip: '更新',
                icon: const Icon(Icons.refresh),
                onPressed: () async {
                  final messenger = ScaffoldMessenger.of(context);
                  try {
                    await controller.updateSubscription(sub);
                    messenger.showSnackBar(const SnackBar(content: Text('更新成功')));
                  } catch (e) {
                    messenger.showSnackBar(SnackBar(content: Text('更新失败: $e')));
                  }
                },
              ),
            IconButton(
              tooltip: '删除',
              icon: const Icon(Icons.delete_outline),
              onPressed: () => controller.deleteSubscription(sub),
            ),
          ],
        ),
      ),
    );
  }
}
