/// Dart mirror of the frozen `cc-contracts` Profile schema (ARCHITECTURE.md §5).
///
/// Kept in lockstep with `rust/crates/cc-contracts/src/profile.rs`. The UI edits
/// this model and ships it to the core as JSON via `cc_load_profile`.
library;

const int profileSchemaVersion = 1;

enum DataPathMode { systemProxy, tun }

class ProfileMeta {
  final String id;
  final String name;
  final int createdAt;
  final int updatedAt;
  final String source;
  const ProfileMeta({
    required this.id,
    required this.name,
    required this.createdAt,
    required this.updatedAt,
    required this.source,
  });

  Map<String, dynamic> toJson() => {
        'id': id,
        'name': name,
        'created_at': createdAt,
        'updated_at': updatedAt,
        'source': source,
      };

  factory ProfileMeta.fromJson(Map<String, dynamic> j) => ProfileMeta(
        id: j['id'] as String,
        name: j['name'] as String,
        createdAt: j['created_at'] as int,
        updatedAt: j['updated_at'] as int,
        source: j['source'] as String,
      );
}

class Node {
  final String id;
  final String name;
  final String kind;
  final String server;
  final int port;
  final Map<String, dynamic> params;
  const Node({
    required this.id,
    required this.name,
    required this.kind,
    required this.server,
    required this.port,
    this.params = const {},
  });

  Map<String, dynamic> toJson() =>
      {'id': id, 'name': name, 'kind': kind, 'server': server, 'port': port, 'params': params};

  factory Node.fromJson(Map<String, dynamic> j) => Node(
        id: j['id'] as String,
        name: j['name'] as String,
        kind: j['kind'] as String,
        server: j['server'] as String,
        port: j['port'] as int,
        params: (j['params'] as Map<String, dynamic>?) ?? const {},
      );
}

class ProxyGroup {
  final String id;
  final String name;
  final String kind; // select | url-test | fallback | load-balance
  final List<String> members;
  const ProxyGroup({required this.id, required this.name, required this.kind, required this.members});

  Map<String, dynamic> toJson() => {'id': id, 'name': name, 'kind': kind, 'members': members};

  factory ProxyGroup.fromJson(Map<String, dynamic> j) => ProxyGroup(
        id: j['id'] as String,
        name: j['name'] as String,
        kind: j['kind'] as String,
        members: (j['members'] as List).cast<String>(),
      );
}

/// The sync metadata reserved from day one (ARCHITECTURE.md §10).
class SyncMeta {
  final int rev;
  final int updatedAt;
  final String deviceId;
  final String origin; // local | remote | merged
  const SyncMeta({required this.rev, required this.updatedAt, required this.deviceId, required this.origin});

  Map<String, dynamic> toJson() =>
      {'rev': rev, 'updated_at': updatedAt, 'device_id': deviceId, 'origin': origin};

  factory SyncMeta.fromJson(Map<String, dynamic> j) => SyncMeta(
        rev: j['rev'] as int,
        updatedAt: j['updated_at'] as int,
        deviceId: j['device_id'] as String,
        origin: j['origin'] as String,
      );
}

/// The canonical profile. Frozen top-level keys.
class Profile {
  final int schemaVersion;
  final ProfileMeta meta;
  final SyncMeta sync;
  final List<Node> nodes;
  final List<ProxyGroup> groups;
  final List<Map<String, dynamic>> rules;
  final Map<String, dynamic> dns;
  final List<Map<String, dynamic>> inbounds;
  final Map<String, dynamic> settings;

  const Profile({
    required this.schemaVersion,
    required this.meta,
    required this.sync,
    this.nodes = const [],
    this.groups = const [],
    this.rules = const [],
    this.dns = const {},
    this.inbounds = const [],
    this.settings = const {},
  });

  Map<String, dynamic> toJson() => {
        'schema_version': schemaVersion,
        'meta': meta.toJson(),
        'sync': sync.toJson(),
        'nodes': nodes.map((n) => n.toJson()).toList(),
        'groups': groups.map((g) => g.toJson()).toList(),
        'rules': rules,
        'dns': dns,
        'inbounds': inbounds,
        'settings': settings,
      };

  factory Profile.fromJson(Map<String, dynamic> j) => Profile(
        schemaVersion: j['schema_version'] as int,
        meta: ProfileMeta.fromJson(j['meta'] as Map<String, dynamic>),
        sync: SyncMeta.fromJson(j['sync'] as Map<String, dynamic>),
        nodes: (j['nodes'] as List? ?? []).map((e) => Node.fromJson(e as Map<String, dynamic>)).toList(),
        groups: (j['groups'] as List? ?? []).map((e) => ProxyGroup.fromJson(e as Map<String, dynamic>)).toList(),
        rules: (j['rules'] as List? ?? []).cast<Map<String, dynamic>>(),
        dns: (j['dns'] as Map<String, dynamic>?) ?? const {},
        inbounds: (j['inbounds'] as List? ?? []).cast<Map<String, dynamic>>(),
        settings: (j['settings'] as Map<String, dynamic>?) ?? const {},
      );
}
