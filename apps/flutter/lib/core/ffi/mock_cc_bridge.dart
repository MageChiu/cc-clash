/// A pure-Dart mock of [CcBridge] mirroring the behavior of `cc-mock-core`.
///
/// It drives the same runtime state machine and emits the same event shapes as
/// the real core, plus a realistic Clash control surface: multiple proxy groups
/// and nodes, randomized delays, a flowing connection table, and moving traffic
/// totals. This lets the entire ClashX-style UI be built and demoed without the
/// native `cc-ffi` library (built by the Flutter+Rust toolchain, absent here).
library;

import 'dart:async';
import 'dart:convert';
import 'dart:math';

import 'cc_bridge.dart';

class MockCcBridge implements CcBridge {
  final _controller = StreamController<String>.broadcast();
  final _rng = Random(42);
  int _seq = 0;
  String? _profileId;
  String _state = 'idle';
  int _diag = 0;
  String _mode = 'rule';

  // Simulated control-plane state.
  final Map<String, String> _selection = {'PROXY': 'HK-01', 'Media': 'HK-01'};
  final Map<String, int> _delays = {};
  final List<Map<String, dynamic>> _conns = [];
  int _downloadTotal = 0;
  int _uploadTotal = 0;
  Timer? _ticker;

  static const _nodeNames = ['HK-01', 'HK-02', 'JP-Tokyo', 'US-LA', 'SG-01'];
  static const _nodeTypes = {
    'HK-01': 'Shadowsocks',
    'HK-02': 'Trojan',
    'JP-Tokyo': 'Vless',
    'US-LA': 'Trojan',
    'SG-01': 'Shadowsocks',
  };

  int get _now => DateTime.now().millisecondsSinceEpoch;

  void _emitState(String state) {
    _state = state;
    _seq += 1;
    _controller.add('{"seq":$_seq,"ts_ms":$_now,"kind":"runtime_state","payload":"$state"}');
  }

  @override
  Future<void> init({required bool mock}) async {}

  @override
  Future<void> loadProfile(String profileJson) async {
    _emitState('loading');
    final match = RegExp('"id"\\s*:\\s*"([^"]+)"').firstMatch(profileJson);
    _profileId = match?.group(1) ?? 'unknown';
    _emitState('ready');
  }

  @override
  Future<void> start() async {
    if (_profileId == null) {
      throw StateError('no profile loaded');
    }
    _emitState('starting');
    _emitState('running');
    _startTicker();
  }

  @override
  Future<void> stop() async {
    _ticker?.cancel();
    _ticker = null;
    _conns.clear();
    _emitState('stopping');
    _emitState('idle');
  }

  @override
  Future<void> select(String groupId, String member) async {
    _selection[groupId] = member;
  }

  @override
  Future<String> status() async =>
      '{"state":"$_state","profile_id":${_profileId == null ? 'null' : '"$_profileId"'},"selections":[],"last_seq":$_seq}';

  @override
  Stream<String> events() => _controller.stream;

  @override
  Future<String> runDiagnosis() async {
    _diag += 1;
    final session = 'mock-diag-$_diag';
    const steps = ['profile_loaded', 'inbound_listening', 'outbound_dials'];
    for (var i = 0; i < steps.length; i++) {
      _seq += 1;
      _controller.add(
          '{"seq":$_seq,"ts_ms":$_now,"kind":"diagnosis_step","payload":{"session_id":"$session","index":$i,"name":"${steps[i]}","ok":true,"terminal":false}}');
    }
    _seq += 1;
    _controller.add(
        '{"seq":$_seq,"ts_ms":$_now,"kind":"diagnosis_step","payload":{"session_id":"$session","index":${steps.length},"name":"verdict","ok":true,"detail":"mock ok","terminal":true}}');
    return session;
  }

  // ---- Clash control surface ----

  @override
  Future<String> proxies() async {
    final map = <String, dynamic>{};
    // Built-ins.
    map['DIRECT'] = {'name': 'DIRECT', 'type': 'Direct'};
    map['REJECT'] = {'name': 'REJECT', 'type': 'Reject'};
    // Nodes: imported subscription nodes if present, else the built-in demo set.
    final nodes = _importedNodes ?? _nodeNames;
    for (final n in nodes) {
      final hist = _delays.containsKey(n)
          ? [
              {'time': DateTime.now().toUtc().toIso8601String(), 'delay': _delays[n]}
            ]
          : <Map<String, dynamic>>[];
      map[n] = {'name': n, 'type': _nodeTypes[n] ?? 'Shadowsocks', 'history': hist};
    }
    // Groups.
    map['PROXY'] = {
      'name': 'PROXY',
      'type': 'Selector',
      'now': _selection['PROXY'],
      'all': nodes,
    };
    if (_importedNodes == null) {
      map['Media'] = {
        'name': 'Media',
        'type': 'URLTest',
        'now': _selection['Media'],
        'all': ['HK-01', 'JP-Tokyo', 'SG-01'],
      };
    }
    return jsonEncode({'proxies': map});
  }

  @override
  Future<String> testDelay(String name, String testUrl, int timeoutMs) async {
    // Simulate a network probe.
    await Future<void>.delayed(const Duration(milliseconds: 120));
    final delay = 30 + _rng.nextInt(280);
    _delays[name] = delay;
    return jsonEncode({'delay': delay});
  }

  @override
  Future<String> connections() async {
    return jsonEncode({
      'downloadTotal': _downloadTotal,
      'uploadTotal': _uploadTotal,
      'connections': _conns,
      'memory': 24 * 1024 * 1024 + _rng.nextInt(8 * 1024 * 1024),
    });
  }

  @override
  Future<void> closeConnection(String id) async {
    _conns.removeWhere((c) => c['id'] == id);
  }

  @override
  Future<void> closeAllConnections() async {
    _conns.clear();
  }

  @override
  Future<String> getMode() async => jsonEncode({'mode': _mode});

  @override
  Future<void> setMode(String mode) async {
    _mode = mode;
  }

  @override
  Future<String> rules() async {
    return jsonEncode({
      'rules': [
        {'type': 'DomainSuffix', 'payload': 'google.com', 'proxy': 'PROXY'},
        {'type': 'DomainKeyword', 'payload': 'youtube', 'proxy': 'Media'},
        {'type': 'DomainSuffix', 'payload': 'cn', 'proxy': 'DIRECT'},
        {'type': 'IpCidr', 'payload': '192.168.0.0/16', 'proxy': 'DIRECT'},
        {'type': 'Match', 'payload': '', 'proxy': 'PROXY'},
      ]
    });
  }

  @override
  Future<String> version() async => jsonEncode({'version': '0.1.0-mock', 'meta': true});

  // ---- Subscription import (mock: lightweight YAML/base64 name extraction) ----

  @override
  Future<String> parseSubscription(String content, String source, String format) async {
    final names = _extractNodeNames(content);
    if (names.isEmpty) {
      throw StateError('mock: no usable nodes in subscription');
    }
    return jsonEncode(_buildProfileJson(source, names));
  }

  @override
  Future<String> importSubscription(String content, String source, String format) async {
    final json = await parseSubscription(content, source, format);
    _profileId = source;
    // Reflect the imported nodes in the mock's proxy view.
    final names = _extractNodeNames(content);
    if (names.isNotEmpty) {
      _importedNodes = names;
      _selection['PROXY'] = names.first;
    }
    return json;
  }

  List<String>? _importedNodes;

  /// Extract node names from a Clash YAML `name:` list or `ss://...#name` URIs.
  List<String> _extractNodeNames(String content) {
    final names = <String>[];
    final nameRe = RegExp(r'-\s*name:\s*["\x27]?([^"\x27\n]+)["\x27]?');
    for (final m in nameRe.allMatches(content)) {
      names.add(m.group(1)!.trim());
    }
    if (names.isEmpty) {
      final tagRe = RegExp(r'#([^\n]+)');
      for (final m in tagRe.allMatches(content)) {
        names.add(Uri.decodeComponent(m.group(1)!.trim()));
      }
    }
    return names;
  }

  Map<String, dynamic> _buildProfileJson(String source, List<String> names) {
    final now = _now;
    return {
      'schema_version': 1,
      'meta': {'id': source, 'name': source, 'created_at': now, 'updated_at': now, 'source': 'subscription:$source'},
      'sync': {'rev': 0, 'updated_at': now, 'device_id': 'mock', 'origin': 'remote'},
      'nodes': [
        for (var i = 0; i < names.length; i++)
          {'id': 'node-$i', 'name': names[i], 'kind': 'ss', 'server': 'example.com', 'port': 8388, 'params': {}}
      ],
      'groups': [
        {'id': 'PROXY', 'name': 'PROXY', 'kind': 'select', 'members': [for (var i = 0; i < names.length; i++) 'node-$i']}
      ],
      'rules': [
        {'kind': 'match', 'value': '', 'target': 'PROXY'}
      ],
      'dns': {},
      'inbounds': [
        {'mixed': {'listen': '127.0.0.1', 'port': 7890}}
      ],
      'settings': {},
    };
  }

  // ---- Simulation ticker: drives traffic + a flowing connection table ----

  void _startTicker() {
    const hosts = [
      'www.google.com',
      'youtube.com',
      'github.com',
      'api.openai.com',
      'cdn.jsdelivr.net',
    ];
    _ticker = Timer.periodic(const Duration(seconds: 1), (_) {
      // Occasionally open a new connection.
      if (_conns.length < 8 && _rng.nextDouble() < 0.6) {
        final host = hosts[_rng.nextInt(hosts.length)];
        final node = _selection['PROXY'] ?? 'HK-01';
        _conns.add({
          'id': 'conn-${_seq + 1}-${_rng.nextInt(9999)}',
          'metadata': {
            'network': 'tcp',
            'type': 'Mixed',
            'sourceIP': '127.0.0.1',
            'destinationIP': '',
            'sourcePort': '${40000 + _rng.nextInt(20000)}',
            'destinationPort': '443',
            'host': host,
          },
          'upload': 0,
          'download': 0,
          'start': DateTime.now().toUtc().toIso8601String(),
          'chains': [node, 'PROXY'],
          'rule': 'DomainSuffix',
          'rulePayload': host,
        });
      }
      // Grow bytes on live connections + totals.
      var upDelta = 0;
      var downDelta = 0;
      for (final c in _conns) {
        final u = 200 + _rng.nextInt(4000);
        final d = 1000 + _rng.nextInt(80000);
        c['upload'] = (c['upload'] as int) + u;
        c['download'] = (c['download'] as int) + d;
        upDelta += u;
        downDelta += d;
      }
      _uploadTotal += upDelta;
      _downloadTotal += downDelta;
      // Occasionally close one.
      if (_conns.length > 3 && _rng.nextDouble() < 0.3) {
        _conns.removeAt(0);
      }
      // Emit a traffic_stat event so the overview chart animates.
      _seq += 1;
      _controller.add(jsonEncode({
        'seq': _seq,
        'ts_ms': _now,
        'kind': 'traffic_stat',
        'payload': {
          'up_bytes': _uploadTotal,
          'down_bytes': _downloadTotal,
          'up_bps': upDelta,
          'down_bps': downDelta,
          'active_connections': _conns.length,
        }
      }));
    });
  }

  void dispose() {
    _ticker?.cancel();
    _controller.close();
  }
}
