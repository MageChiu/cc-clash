/// Dart mirror of the frozen `cc-contracts` Error taxonomy (ARCHITECTURE.md §7).
///
/// Kept in lockstep with `rust/crates/cc-contracts/src/error.rs`. The FFI layer
/// ships errors as JSON; [CcError.fromJson] parses them.
library;

enum ErrorDomain {
  config,
  subscription,
  runtime,
  inbound,
  outbound,
  router,
  dns,
  platform,
  ffi;

  static ErrorDomain fromString(String s) =>
      ErrorDomain.values.firstWhere((d) => d.name == s, orElse: () => ErrorDomain.ffi);
}

class CcError implements Exception {
  final int code;
  final ErrorDomain domain;
  final String message;
  final bool retriable;
  final CcError? cause;

  const CcError({
    required this.code,
    required this.domain,
    required this.message,
    this.retriable = false,
    this.cause,
  });

  factory CcError.fromJson(Map<String, dynamic> json) => CcError(
        code: json['code'] as int,
        domain: ErrorDomain.fromString(json['domain'] as String),
        message: json['message'] as String? ?? '',
        retriable: json['retriable'] as bool? ?? false,
        cause: json['cause'] == null
            ? null
            : CcError.fromJson(json['cause'] as Map<String, dynamic>),
      );

  @override
  String toString() => '[${domain.name}:$code] $message';
}
