/// Overview screen (B2): live up/down speed chart, connection count, memory,
/// current mode selector — the ClashX "概览" tab. Reads only [AppState].
library;

import 'package:flutter/material.dart';

import '../../core/models/control.dart';
import '../../core/state/app_controller.dart';
import '../../core/util/format.dart';

class OverviewScreen extends StatelessWidget {
  final AppState state;
  final AppController controller;
  const OverviewScreen({super.key, required this.state, required this.controller});

  @override
  Widget build(BuildContext context) {
    return ListView(
      padding: const EdgeInsets.all(20),
      children: [
        Text('概览', style: Theme.of(context).textTheme.headlineSmall),
        const SizedBox(height: 16),
        _ModeSelector(mode: state.mode, onChanged: controller.setMode),
        const SizedBox(height: 16),
        Row(
          children: [
            Expanded(child: _StatCard(label: '上传', value: formatSpeed(state.upBps), icon: Icons.upload, color: Colors.blue)),
            const SizedBox(width: 12),
            Expanded(child: _StatCard(label: '下载', value: formatSpeed(state.downBps), icon: Icons.download, color: Colors.green)),
            const SizedBox(width: 12),
            Expanded(child: _StatCard(label: '连接数', value: '${state.connections.connections.length}', icon: Icons.swap_horiz, color: Colors.orange)),
            const SizedBox(width: 12),
            Expanded(child: _StatCard(label: '内存', value: formatBytes(state.connections.memory), icon: Icons.memory, color: Colors.purple)),
          ],
        ),
        const SizedBox(height: 20),
        Card(
          child: Padding(
            padding: const EdgeInsets.all(16),
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  children: [
                    Text('实时流量', style: Theme.of(context).textTheme.titleMedium),
                    const Spacer(),
                    _legendDot(Colors.blue, '上传'),
                    const SizedBox(width: 12),
                    _legendDot(Colors.green, '下载'),
                  ],
                ),
                const SizedBox(height: 12),
                SizedBox(
                  height: 200,
                  child: CustomPaint(
                    painter: _SpeedChartPainter(state.traffic),
                    size: Size.infinite,
                  ),
                ),
              ],
            ),
          ),
        ),
        const SizedBox(height: 16),
        Card(
          child: ListTile(
            leading: const Icon(Icons.info_outline),
            title: Text('内核版本: ${state.version?.version ?? '—'}'),
            subtitle: Text('总上传 ${formatBytes(state.connections.uploadTotal)} · 总下载 ${formatBytes(state.connections.downloadTotal)}'),
          ),
        ),
      ],
    );
  }

  Widget _legendDot(Color c, String label) => Row(
        mainAxisSize: MainAxisSize.min,
        children: [Icon(Icons.circle, size: 10, color: c), const SizedBox(width: 4), Text(label)],
      );
}

class _ModeSelector extends StatelessWidget {
  final OutboundMode mode;
  final ValueChanged<OutboundMode> onChanged;
  const _ModeSelector({required this.mode, required this.onChanged});

  @override
  Widget build(BuildContext context) {
    return SegmentedButton<OutboundMode>(
      segments: const [
        ButtonSegment(value: OutboundMode.rule, label: Text('规则'), icon: Icon(Icons.rule)),
        ButtonSegment(value: OutboundMode.global, label: Text('全局'), icon: Icon(Icons.public)),
        ButtonSegment(value: OutboundMode.direct, label: Text('直连'), icon: Icon(Icons.arrow_forward)),
      ],
      selected: {mode},
      onSelectionChanged: (s) => onChanged(s.first),
    );
  }
}

class _StatCard extends StatelessWidget {
  final String label;
  final String value;
  final IconData icon;
  final Color color;
  const _StatCard({required this.label, required this.value, required this.icon, required this.color});

  @override
  Widget build(BuildContext context) {
    return Card(
      child: Padding(
        padding: const EdgeInsets.all(16),
        child: Column(
          crossAxisAlignment: CrossAxisAlignment.start,
          children: [
            Icon(icon, color: color),
            const SizedBox(height: 8),
            Text(value, style: Theme.of(context).textTheme.titleLarge),
            Text(label, style: Theme.of(context).textTheme.bodySmall),
          ],
        ),
      ),
    );
  }
}

/// Paints two line series (up/down) over a 60-point sliding window, autoscaled.
class _SpeedChartPainter extends CustomPainter {
  final List<TrafficPoint> points;
  _SpeedChartPainter(this.points);

  @override
  void paint(Canvas canvas, Size size) {
    final grid = Paint()
      ..color = Colors.grey.withOpacity(0.2)
      ..strokeWidth = 1;
    for (var i = 0; i <= 4; i++) {
      final y = size.height * i / 4;
      canvas.drawLine(Offset(0, y), Offset(size.width, y), grid);
    }
    if (points.length < 2) return;

    var maxV = 1;
    for (final p in points) {
      if (p.up > maxV) maxV = p.up;
      if (p.down > maxV) maxV = p.down;
    }

    Path buildPath(int Function(TrafficPoint) sel) {
      final path = Path();
      final n = points.length;
      for (var i = 0; i < n; i++) {
        final x = size.width * i / (n - 1);
        final y = size.height - (sel(points[i]) / maxV) * size.height;
        if (i == 0) {
          path.moveTo(x, y);
        } else {
          path.lineTo(x, y);
        }
      }
      return path;
    }

    final up = Paint()
      ..color = Colors.blue
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    final down = Paint()
      ..color = Colors.green
      ..style = PaintingStyle.stroke
      ..strokeWidth = 2;
    canvas.drawPath(buildPath((p) => p.down), down);
    canvas.drawPath(buildPath((p) => p.up), up);
  }

  @override
  bool shouldRepaint(covariant _SpeedChartPainter old) => old.points != points;
}
