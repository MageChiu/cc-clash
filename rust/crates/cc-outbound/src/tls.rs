//! Shared TLS client plumbing (Outbound Agent).
//!
//! A single rustls `ClientConfig` (webpki roots) shared across TLS-based
//! outbounds (Trojan, VMess-over-TLS, ...). Callers dial a plain TCP stream and
//! wrap it here, supplying the SNI server name. An `insecure` connector that
//! skips certificate verification is provided for tests and for the (opt-in)
//! `skip-cert-verify` node option airports sometimes require.

use std::sync::Arc;

use cc_contracts::{CcError, CcResult, ErrorDomain};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::crypto::ring;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::rustls::ClientConfig;
use tokio_rustls::TlsConnector;

/// Build the shared verifying client config (system webpki roots).
fn verifying_config() -> Arc<ClientConfig> {
    let mut roots = tokio_rustls::rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("ring provider supports default protocol versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    Arc::new(config)
}

/// Build a config that accepts any server certificate. Used by tests and by the
/// `skip-cert-verify` node option (many airports front self-signed certs).
fn insecure_config() -> Arc<ClientConfig> {
    let config = ClientConfig::builder_with_provider(Arc::new(ring::default_provider()))
        .with_safe_default_protocol_versions()
        .expect("ring provider supports default protocol versions")
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(danger::NoVerifier))
        .with_no_client_auth();
    Arc::new(config)
}

/// Wrap `tcp` in TLS, using `sni` as the SNI/server name. When `skip_verify`
/// is set the server certificate is not validated.
pub async fn connect(
    tcp: TcpStream,
    sni: &str,
    skip_verify: bool,
) -> CcResult<TlsStream<TcpStream>> {
    let config = if skip_verify {
        insecure_config()
    } else {
        verifying_config()
    };
    let connector = TlsConnector::from(config);
    let server_name = ServerName::try_from(sni.to_string())
        .map_err(|_| CcError::new(5040, ErrorDomain::Outbound, format!("invalid SNI: {sni}")))?;
    connector.connect(server_name, tcp).await.map_err(|e| {
        CcError::new(
            5041,
            ErrorDomain::Outbound,
            format!("TLS handshake failed: {e}"),
        )
        .retriable()
    })
}

mod danger {
    use tokio_rustls::rustls::client::danger::{
        HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier,
    };
    use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName, UnixTime};
    use tokio_rustls::rustls::{DigitallySignedStruct, Error, SignatureScheme};

    #[derive(Debug)]
    pub struct NoVerifier;

    impl ServerCertVerifier for NoVerifier {
        fn verify_server_cert(
            &self,
            _end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _server_name: &ServerName<'_>,
            _ocsp_response: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, Error> {
            Ok(ServerCertVerified::assertion())
        }

        fn verify_tls12_signature(
            &self,
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            Ok(HandshakeSignatureValid::assertion())
        }

        fn verify_tls13_signature(
            &self,
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, Error> {
            Ok(HandshakeSignatureValid::assertion())
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            vec![
                SignatureScheme::RSA_PKCS1_SHA256,
                SignatureScheme::RSA_PKCS1_SHA384,
                SignatureScheme::RSA_PKCS1_SHA512,
                SignatureScheme::ECDSA_NISTP256_SHA256,
                SignatureScheme::ECDSA_NISTP384_SHA384,
                SignatureScheme::ED25519,
                SignatureScheme::RSA_PSS_SHA256,
                SignatureScheme::RSA_PSS_SHA384,
                SignatureScheme::RSA_PSS_SHA512,
            ]
        }
    }
}
