/// App-level subscription record (Product UI). A subscription is a named,
/// remote (or local) source that resolves to a canonical Profile. Persistence
/// is added later; for now the controller holds the list in memory.
library;

class Subscription {
  final String name;

  /// Origin: a URL for remote subscriptions, or a local label / file path.
  final String source;

  /// "clash" | "base64" | "auto".
  final String format;

  /// Last successful update time (ms since epoch), 0 if never.
  final int updatedAt;

  /// Number of nodes parsed at last update.
  final int nodeCount;

  /// Whether this is the currently active profile.
  final bool active;

  const Subscription({
    required this.name,
    required this.source,
    this.format = 'auto',
    this.updatedAt = 0,
    this.nodeCount = 0,
    this.active = false,
  });

  bool get isRemote => source.startsWith('http://') || source.startsWith('https://');

  Subscription copyWith({int? updatedAt, int? nodeCount, bool? active}) => Subscription(
        name: name,
        source: source,
        format: format,
        updatedAt: updatedAt ?? this.updatedAt,
        nodeCount: nodeCount ?? this.nodeCount,
        active: active ?? this.active,
      );
}
