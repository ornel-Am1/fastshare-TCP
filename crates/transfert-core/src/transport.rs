use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    ClientConfig, DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme,
};
use std::sync::Arc;

pub struct IdentiteTls {
    pub cert: CertificateDer<'static>,
    pub cle: PrivateKeyDer<'static>,
}

pub fn generer_identite_tls() -> Result<IdentiteTls, String> {
    let cert = rcgen::generate_simple_self_signed(vec!["transfert.local".to_string()])
        .map_err(|e| format!("{e}"))?;
    let cert_der = cert.cert.der().clone();
    let cle_der = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pair.serialize_der()));
    Ok(IdentiteTls {
        cert: cert_der,
        cle: cle_der,
    })
}

#[derive(Debug)]
struct AccepteToutServeur;
impl ServerCertVerifier for AccepteToutServeur {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::ED25519,
            SignatureScheme::ECDSA_NISTP256_SHA256,
        ]
    }
}

#[derive(Debug)]
struct AccepteToutClient;
impl ClientCertVerifier for AccepteToutClient {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        Ok(ClientCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Ok(HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![
            SignatureScheme::ED25519,
            SignatureScheme::ECDSA_NISTP256_SHA256,
        ]
    }
}

pub fn config_serveur(id: &IdentiteTls) -> Arc<ServerConfig> {
    let mut cfg = ServerConfig::builder()
        .with_client_cert_verifier(Arc::new(AccepteToutClient))
        .with_single_cert(vec![id.cert.clone()], id.cle.clone_key())
        .expect("config serveur");
    cfg.alpn_protocols = vec![b"fastshare/1".to_vec()];
    Arc::new(cfg)
}

pub fn config_client(id: &IdentiteTls) -> Arc<ClientConfig> {
    let mut cfg = ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(AccepteToutServeur))
        .with_client_auth_cert(vec![id.cert.clone()], id.cle.clone_key())
        .expect("config client");
    cfg.alpn_protocols = vec![b"fastshare/1".to_vec()];
    Arc::new(cfg)
}

/// TCP_NODELAY (désactive Nagle : ~40ms de délai évités)
/// + TCP_KEEPALIVE (détection des connexions mortes).
pub fn preparer_tcp(stream: &tokio::net::TcpStream) {
    let _ = stream.set_nodelay(true);
    #[cfg(target_os = "linux")]
    {
        use socket2::{SockRef, TcpKeepalive};
        use std::time::Duration;
        let sock = SockRef::from(stream);
        let ka = TcpKeepalive::new()
            .with_time(Duration::from_secs(60))
            .with_interval(Duration::from_secs(10));
        let _ = sock.set_tcp_keepalive(&ka);
    }
}
