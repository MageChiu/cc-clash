/// Dart mirror of the `cc-contracts::control` domain model (ARCHITECTURE.md §6).
///
/// These types match the Clash / Mihomo External Controller JSON shapes exactly
/// (serde renames included: `type`, `now`, `all`, `sourceIP`, `downloadTotal`,
/// `rulePayload`, ...). They are produced by the FFI (`cc_proxies`,
/// `cc_connections`, `cc_rules`, `cc_version`) and consumed by the state layer.
library;

/// Outbound selection mode (Clash `mode`).
enum OutboundMode {
  rule,
  global,
  direct;

  static OutboundMode fromString(String s) => OutboundMode.values.firstWhere(
        (v) => v.name == s.toLowerCase(),
        orElse: () => OutboundMode.rule,
      );

  String get wire => name;
}

/// One delay measurement for a proxy (Clash `history` element).
class DelayHistory {
  final String time;
  final int delay;
  const DelayHistory({required this.time, required this.delay});

  factory DelayHistory.fromJson(Map<String, dynamic> j) =>
      DelayHistory(time: j['time'] as String? ?? '', delay: (j['delay'] as num?)?.toInt() ?? 0);
}

/// A proxy or proxy-group (Clash `Proxy`).
class ProxyInfo {
  final String name;

  /// Clash type: "Selector"/"URLTest"/"Fallback"/"LoadBalance" for groups;
  /// "Shadowsocks"/"Trojan"/"Vless"/"Direct"/"Reject"/... for nodes.
  final String type;

  /// For groups: the currently selected member name. Empty for plain nodes.
  final String now;

  /// For groups: member names. Empty for plain nodes.
  final List<String> all;

  /// Recent delay measurements (most recent last).
  final List<DelayHistory> history;

  const ProxyInfo({
    required this.name,
    required this.type,
    this.now = '',
    this.all = const [],
    this.history = const [],
  });

  /// True when this entry is a selectable group.
  bool get isGroup =>
      type == 'Selector' || type == 'URLTest' || type == 'Fallback' || type == 'LoadBalance';

  /// The latest delay in ms, or null if never measured / last was a failure(0).
  int? get lastDelay {
    if (history.isEmpty) return null;
    final d = history.last.delay;
    return d == 0 ? null : d;
  }

  factory ProxyInfo.fromJson(Map<String, dynamic> j) => ProxyInfo(
        name: j['name'] as String? ?? '',
        type: j['type'] as String? ?? '',
        now: j['now'] as String? ?? '',
        all: (j['all'] as List?)?.map((e) => e as String).toList() ?? const [],
        history: (j['history'] as List?)
                ?.map((e) => DelayHistory.fromJson(e as Map<String, dynamic>))
                .toList() ??
            const [],
      );
}

/// The `cc_proxies` response: a name -> ProxyInfo map plus convenience views.
class ProxiesResponse {
  final Map<String, ProxyInfo> proxies;
  const ProxiesResponse({required this.proxies});

  factory ProxiesResponse.fromJson(Map<String, dynamic> j) {
    final raw = (j['proxies'] as Map?) ?? const {};
    final map = <String, ProxyInfo>{};
    raw.forEach((k, v) {
      map[k as String] = ProxyInfo.fromJson(v as Map<String, dynamic>);
    });
    return ProxiesResponse(proxies: map);
  }

  /// The selectable groups, in insertion order.
  List<ProxyInfo> get groups => proxies.values.where((p) => p.isGroup).toList();

  ProxyInfo? operator [](String name) => proxies[name];
}

/// Per-connection metadata (Clash `Metadata`).
class ConnectionMetadata {
  final String network;
  final String type;
  final String sourceIp;
  final String destinationIp;
  final String sourcePort;
  final String destinationPort;
  final String host;

  const ConnectionMetadata({
    this.network = 'tcp',
    this.type = '',
    this.sourceIp = '',
    this.destinationIp = '',
    this.sourcePort = '',
    this.destinationPort = '',
    this.host = '',
  });

  /// A human label: host:port, falling back to destinationIP:port.
  String get target {
    final h = host.isNotEmpty ? host : destinationIp;
    return destinationPort.isNotEmpty ? '$h:$destinationPort' : h;
  }

  factory ConnectionMetadata.fromJson(Map<String, dynamic> j) => ConnectionMetadata(
        network: j['network'] as String? ?? 'tcp',
        type: j['type'] as String? ?? '',
        sourceIp: j['sourceIP'] as String? ?? '',
        destinationIp: j['destinationIP'] as String? ?? '',
        sourcePort: j['sourcePort'] as String? ?? '',
        destinationPort: j['destinationPort'] as String? ?? '',
        host: j['host'] as String? ?? '',
      );
}

/// A live connection (Clash `Connection`).
class Connection {
  final String id;
  final ConnectionMetadata metadata;
  final int upload;
  final int download;
  final String start;
  final List<String> chains;
  final String rule;
  final String rulePayload;

  const Connection({
    required this.id,
    required this.metadata,
    this.upload = 0,
    this.download = 0,
    this.start = '',
    this.chains = const [],
    this.rule = '',
    this.rulePayload = '',
  });

  /// The outbound actually used (outermost proxy last in the chain).
  String get outbound => chains.isNotEmpty ? chains.last : '';

  factory Connection.fromJson(Map<String, dynamic> j) => Connection(
        id: j['id'] as String? ?? '',
        metadata: ConnectionMetadata.fromJson(
            (j['metadata'] as Map<String, dynamic>?) ?? const {}),
        upload: (j['upload'] as num?)?.toInt() ?? 0,
        download: (j['download'] as num?)?.toInt() ?? 0,
        start: j['start'] as String? ?? '',
        chains: (j['chains'] as List?)?.map((e) => e as String).toList() ?? const [],
        rule: j['rule'] as String? ?? '',
        rulePayload: j['rulePayload'] as String? ?? '',
      );
}

/// The `cc_connections` response (Clash shape).
class ConnectionsSnapshot {
  final int downloadTotal;
  final int uploadTotal;
  final List<Connection> connections;
  final int memory;

  const ConnectionsSnapshot({
    this.downloadTotal = 0,
    this.uploadTotal = 0,
    this.connections = const [],
    this.memory = 0,
  });

  factory ConnectionsSnapshot.fromJson(Map<String, dynamic> j) => ConnectionsSnapshot(
        downloadTotal: (j['downloadTotal'] as num?)?.toInt() ?? 0,
        uploadTotal: (j['uploadTotal'] as num?)?.toInt() ?? 0,
        connections: (j['connections'] as List?)
                ?.map((e) => Connection.fromJson(e as Map<String, dynamic>))
                .toList() ??
            const [],
        memory: (j['memory'] as num?)?.toInt() ?? 0,
      );
}

/// A rule (Clash `Rule`).
class RuleInfo {
  final String type;
  final String payload;
  final String proxy;
  const RuleInfo({required this.type, required this.payload, required this.proxy});

  factory RuleInfo.fromJson(Map<String, dynamic> j) => RuleInfo(
        type: j['type'] as String? ?? '',
        payload: j['payload'] as String? ?? '',
        proxy: j['proxy'] as String? ?? '',
      );
}

/// Core version (Clash `GET /version`).
class VersionInfo {
  final String version;
  final bool meta;
  const VersionInfo({required this.version, this.meta = false});

  factory VersionInfo.fromJson(Map<String, dynamic> j) => VersionInfo(
        version: j['version'] as String? ?? '',
        meta: j['meta'] as bool? ?? false,
      );
}

/// A point in the rolling traffic history (bytes/sec, derived by the controller).
class TrafficStat {
  final int upBytes;
  final int downBytes;
  final int upBps;
  final int downBps;
  final int activeConnections;

  const TrafficStat({
    this.upBytes = 0,
    this.downBytes = 0,
    this.upBps = 0,
    this.downBps = 0,
    this.activeConnections = 0,
  });

  factory TrafficStat.fromJson(Map<String, dynamic> j) => TrafficStat(
        upBytes: (j['up_bytes'] as num?)?.toInt() ?? 0,
        downBytes: (j['down_bytes'] as num?)?.toInt() ?? 0,
        upBps: (j['up_bps'] as num?)?.toInt() ?? 0,
        downBps: (j['down_bps'] as num?)?.toInt() ?? 0,
        activeConnections: (j['active_connections'] as num?)?.toInt() ?? 0,
      );
}
