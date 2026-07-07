/// Small formatting helpers shared across dashboard screens.
library;

/// Format a byte count as a human string (e.g. "1.2 MB").
String formatBytes(int bytes) {
  if (bytes < 1024) return '$bytes B';
  const units = ['KB', 'MB', 'GB', 'TB'];
  double v = bytes / 1024.0;
  var i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024.0;
    i++;
  }
  return '${v.toStringAsFixed(v >= 100 ? 0 : 1)} ${units[i]}';
}

/// Format a per-second rate (e.g. "1.2 MB/s").
String formatSpeed(int bytesPerSec) => '${formatBytes(bytesPerSec)}/s';

/// A traffic-light color for a latency in ms: green < 150, yellow < 400, red otherwise.
/// Returns null for an unknown/never-measured delay.
int? latencyBucket(int? ms) {
  if (ms == null) return null;
  if (ms < 150) return 0;
  if (ms < 400) return 1;
  return 2;
}
