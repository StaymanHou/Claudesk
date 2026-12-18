//! TLS for the companion link (arch §C, §D): Claudesk's certificate, the ONE crypto-provider
//! constructor, and the pinned client-certificate verifier.
//!
//! ⚠️ **The verifier's two halves are both the gate.** `verify_client_cert` checks the presented
//! certificate is the PINNED one (constant-time SHA-256 compare). `verify_tls13_signature` proves
//! the client HOLDS that certificate's private key, by delegating to the provider's real check.
//! WP1 proved a verifier that skipped the second half accepted the pinned certificate signed by
//! another key. Never return `HandshakeSignatureValid::assertion()` without verifying.

use std::sync::{Arc, RwLock};

use base64::Engine as _;
use rustls::client::danger::HandshakeSignatureValid;
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{
    CertificateError, DigitallySignedStruct, DistinguishedName, ServerConfig, SignatureScheme,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use super::error::LinkError;
use super::identity::LinkIdentity;

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub type Fingerprint = [u8; 32];

/// SHA-256 of a DER certificate: the pin, and the pairing QR's `fp`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn fingerprint(cert_der: &[u8]) -> Fingerprint {
    Sha256::digest(cert_der).into()
}

/// Lowercase hex, as `link.json` and the QR carry it. ⚠️ Never log the result.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn fingerprint_hex(fp: &Fingerprint) -> String {
    fp.iter().map(|b| format!("{b:02x}")).collect()
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn parse_fingerprint_hex(s: &str) -> Option<Fingerprint> {
    if s.len() != 64 {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, chunk) in s.as_bytes().chunks(2).enumerate() {
        let hex = std::str::from_utf8(chunk).ok()?;
        out[i] = u8::from_str_radix(hex, 16).ok()?;
    }
    Some(out)
}

/// The ONE `ring` crypto provider for the link.
///
/// Operator decision A (WP1, 2026-12-18; arch §D): keep `ring`, not `aws-lc-rs`.
/// `rustls::crypto::ring::default_provider()` is deprecated from rustls 0.23.48 (no post-quantum
/// key exchange). The repo locks 0.23.42; this is the only call site, so a `cargo update` past
/// 0.23.48 trips nowhere else. Revisit only if rustls removes `ring`.
#[allow(deprecated)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// Claudesk's link identity: a self-signed ECDSA P-256 / SHA-256 certificate and its key.
#[derive(Clone)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct LinkCert {
    pub cert_der: CertificateDer<'static>,
    pub key_pkcs8: Vec<u8>,
    pub fingerprint: Fingerprint,
}

impl std::fmt::Debug for LinkCert {
    // Key material and the pin stay out of any debug print.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LinkCert { .. }")
    }
}

#[derive(Serialize, Deserialize)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
struct LinkCertBlob {
    v: u32,
    cert: String,
    key: String,
}

impl LinkCert {
    /// Generate a fresh certificate, CN `Claudesk <identity>`.
    ///
    /// ⚠️ Always `generate_for(&PKCS_ECDSA_P256_SHA256)`: rcgen 0.14's `KeyPair::generate()` is
    /// **P-384** (WP1 build finding), and the phone side expects P-256 (Android Keystore signs
    /// only NIST curves, P-256 the common one).
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn generate(identity: LinkIdentity) -> Result<Self, LinkError> {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let mut params = rcgen::CertificateParams::new(Vec::<String>::new())?;
        let mut dn = rcgen::DistinguishedName::new();
        dn.push(
            rcgen::DnType::CommonName,
            format!("Claudesk {}", identity.wire()),
        );
        params.distinguished_name = dn;
        let cert = params.self_signed(&key)?;
        let cert_der = cert.der().clone();
        let fingerprint = fingerprint(&cert_der);
        Ok(LinkCert {
            cert_der,
            key_pkcs8: key.serialize_der(),
            fingerprint,
        })
    }

    /// The key-store blob (JSON, base64 fields). The certificate is stored, not re-derived: a
    /// re-signed certificate would have a new fingerprint and break the phone's pin.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn to_blob(&self) -> Vec<u8> {
        let b64 = base64::engine::general_purpose::STANDARD;
        let blob = LinkCertBlob {
            v: 1,
            cert: b64.encode(self.cert_der.as_ref()),
            key: b64.encode(&self.key_pkcs8),
        };
        serde_json::to_vec(&blob).unwrap_or_default()
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn from_blob(bytes: &[u8]) -> Result<Self, LinkError> {
        let b64 = base64::engine::general_purpose::STANDARD;
        let blob: LinkCertBlob =
            serde_json::from_slice(bytes).map_err(|_| LinkError::BadKeyBlob)?;
        if blob.v != 1 {
            return Err(LinkError::BadKeyBlob);
        }
        let cert = b64.decode(blob.cert).map_err(|_| LinkError::BadKeyBlob)?;
        let key = b64.decode(blob.key).map_err(|_| LinkError::BadKeyBlob)?;
        // The key must load as P-256, or the blob is not ours.
        rcgen::KeyPair::from_pkcs8_der_and_sign_algo(
            &PrivatePkcs8KeyDer::from(key.clone()),
            &rcgen::PKCS_ECDSA_P256_SHA256,
        )
        .map_err(|_| LinkError::BadKeyBlob)?;
        let cert_der = CertificateDer::from(cert);
        Ok(LinkCert {
            fingerprint: fingerprint(&cert_der),
            cert_der,
            key_pkcs8: key,
        })
    }
}

// ---------------------------------------------------------------------------------------------
// The pin policy + the verifier
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
struct PolicyState {
    pin: Option<Fingerprint>,
    pairing_open: bool,
}

/// What the verifier admits, shared with the server and the pairing state machine. One instance
/// per running listener; the server reads it again after the handshake ([`classify_peer`]).
#[derive(Debug, Default)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct PinPolicy {
    state: RwLock<PolicyState>,
}

impl PinPolicy {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn new(pin: Option<Fingerprint>) -> Self {
        PinPolicy {
            state: RwLock::new(PolicyState {
                pin,
                pairing_open: false,
            }),
        }
    }

    fn get(&self) -> PolicyState {
        *self.state.read().unwrap_or_else(|p| p.into_inner())
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn set_pin(&self, pin: Option<Fingerprint>) {
        self.state.write().unwrap_or_else(|p| p.into_inner()).pin = pin;
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn set_pairing_open(&self, open: bool) {
        self.state
            .write()
            .unwrap_or_else(|p| p.into_inner())
            .pairing_open = open;
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn pairing_open(&self) -> bool {
        self.get().pairing_open
    }
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn is_pinned(state: &PolicyState, presented: &Fingerprint) -> bool {
    match &state.pin {
        Some(pin) => bool::from(pin.ct_eq(presented)),
        None => false,
    }
}

/// The pinned client-certificate verifier (arch §D). TLS 1.3 only (enforced by the
/// [`server_config`] protocol list), client auth offered AND mandatory, empty root hints.
#[derive(Debug)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct PinnedClientVerifier {
    policy: Arc<PinPolicy>,
    algs: WebPkiSupportedAlgorithms,
}

impl PinnedClientVerifier {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn new(policy: Arc<PinPolicy>, provider: &CryptoProvider) -> Self {
        PinnedClientVerifier {
            policy,
            algs: provider.signature_verification_algorithms,
        }
    }
}

impl ClientCertVerifier for PinnedClientVerifier {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    /// The pinned certificate, or (only while pairing is open) any certificate, whose key
    /// possession the signature check below still proves. Mismatch → handshake failure, no
    /// fallback.
    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        let state = self.policy.get();
        let presented = fingerprint(end_entity);
        if is_pinned(&state, &presented) || state.pairing_open {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::Error::InvalidCertificate(
                CertificateError::ApplicationVerificationFailure,
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // Unreachable in practice (the server config is TLS 1.3 only); still a real check.
        rustls::crypto::verify_tls12_signature(message, cert, dss, &self.algs)
    }

    /// ⚠️ THE key-possession proof: delegate to the provider's real signature check.
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(message, cert, dss, &self.algs)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.algs.supported_schemes()
    }
}

/// The server config for one listener: TLS 1.3 only, the pinned verifier, Claudesk's
/// certificate.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn server_config(
    cert: &LinkCert,
    policy: Arc<PinPolicy>,
) -> Result<Arc<ServerConfig>, LinkError> {
    let provider = provider();
    let verifier = Arc::new(PinnedClientVerifier::new(policy, &provider));
    let config = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(verifier)
        .with_single_cert(
            vec![cert.cert_der.clone()],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(cert.key_pkcs8.clone())),
        )?;
    Ok(Arc::new(config))
}

/// How the server treats a connection after its handshake completed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum PeerClass {
    /// The pinned phone: authenticated.
    Pinned,
    /// An unpinned certificate admitted while pairing was open; only `pair` is accepted on it.
    Pairing { cert_sha256: Fingerprint },
    /// Pairing closed between the handshake and now: close the connection.
    Rejected,
}

/// Classify a completed handshake's peer against the policy as it is NOW (pairing can close
/// between the verifier's decision and this read).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn classify_peer(policy: &PinPolicy, peer_cert_der: &[u8]) -> PeerClass {
    let state = policy.get();
    let presented = fingerprint(peer_cert_der);
    if is_pinned(&state, &presented) {
        PeerClass::Pinned
    } else if state.pairing_open {
        PeerClass::Pairing {
            cert_sha256: presented,
        }
    } else {
        PeerClass::Rejected
    }
}

// ---------------------------------------------------------------------------------------------
// Test helpers (also used by the Phase 2 server tests)
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod test_support {
    use super::*;
    use rustls::client::danger::{ServerCertVerified, ServerCertVerifier};
    use rustls::client::ResolvesClientCert;
    use rustls::pki_types::ServerName;
    use rustls::sign::CertifiedKey;
    use rustls::ClientConfig;
    use tokio::net::{TcpListener, TcpStream};

    /// A test-only server verifier: accept exactly Claudesk's certificate by fingerprint.
    #[derive(Debug)]
    struct PinnedServer {
        pin: Fingerprint,
        algs: WebPkiSupportedAlgorithms,
    }

    impl ServerCertVerifier for PinnedServer {
        fn verify_server_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            _i: &[CertificateDer<'_>],
            _n: &ServerName<'_>,
            _o: &[u8],
            _now: UnixTime,
        ) -> Result<ServerCertVerified, rustls::Error> {
            if fingerprint(end_entity) == self.pin {
                Ok(ServerCertVerified::assertion())
            } else {
                Err(rustls::Error::InvalidCertificate(
                    CertificateError::ApplicationVerificationFailure,
                ))
            }
        }
        fn verify_tls12_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(m, c, d, &self.algs)
        }
        fn verify_tls13_signature(
            &self,
            m: &[u8],
            c: &CertificateDer<'_>,
            d: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(m, c, d, &self.algs)
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.algs.supported_schemes()
        }
    }

    /// Presents `cert` but signs with `key`: the right certificate WITHOUT its key when they
    /// differ. `CertifiedKey::new` does no consistency check, which is the point.
    #[derive(Debug)]
    struct FixedClientCert(Arc<CertifiedKey>);

    impl ResolvesClientCert for FixedClientCert {
        fn resolve(&self, _h: &[&[u8]], _s: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
            Some(self.0.clone())
        }
        fn has_certs(&self) -> bool {
            true
        }
    }

    pub(crate) enum ClientAuth<'a> {
        None,
        Cert(&'a LinkCert),
        /// Present the first certificate, sign with the second's key.
        CertWithKeyOf(&'a LinkCert, &'a LinkCert),
    }

    pub(crate) fn client_config(
        server: &LinkCert,
        auth: ClientAuth<'_>,
        tls12_only: bool,
    ) -> Arc<ClientConfig> {
        let provider = provider();
        let versions: &[&rustls::SupportedProtocolVersion] = if tls12_only {
            &[&rustls::version::TLS12]
        } else {
            &[&rustls::version::TLS13]
        };
        let builder = ClientConfig::builder_with_provider(provider.clone())
            .with_protocol_versions(versions)
            .expect("versions")
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(PinnedServer {
                pin: server.fingerprint,
                algs: provider.signature_verification_algorithms,
            }));
        let key_of = |c: &LinkCert| {
            provider
                .key_provider
                .load_private_key(PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(
                    c.key_pkcs8.clone(),
                )))
                .expect("load key")
        };
        let config = match auth {
            ClientAuth::None => builder.with_no_client_auth(),
            ClientAuth::Cert(c) => builder.with_client_cert_resolver(Arc::new(FixedClientCert(
                Arc::new(CertifiedKey::new(vec![c.cert_der.clone()], key_of(c))),
            ))),
            ClientAuth::CertWithKeyOf(c, k) => {
                builder.with_client_cert_resolver(Arc::new(FixedClientCert(Arc::new(
                    CertifiedKey::new(vec![c.cert_der.clone()], key_of(k)),
                ))))
            }
        };
        Arc::new(config)
    }

    /// One real TLS handshake on loopback. Returns the server's verdict: `Ok(Some(class))` when
    /// the server completed the handshake with a client certificate, `Ok(None)` when it completed
    /// WITHOUT one (only possible if client auth stopped being mandatory), `Err(text)` when the
    /// server refused the handshake. A TLS 1.3 client
    /// certificate is checked AFTER the client's half finishes, so the server side is the
    /// authority, not the client's `connect` result.
    pub(crate) async fn handshake(
        server_cert: &LinkCert,
        policy: Arc<PinPolicy>,
        client: Arc<ClientConfig>,
    ) -> Result<Option<PeerClass>, String> {
        let config = server_config(server_cert, policy.clone()).expect("server config");
        let acceptor = tokio_rustls::TlsAcceptor::from(config);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");

        let server = tokio::spawn(async move {
            let (tcp, _) = listener.accept().await.map_err(|e| e.to_string())?;
            let tls = acceptor.accept(tcp).await.map_err(|e| e.to_string())?;
            let (_, conn) = tls.get_ref();
            let class = conn
                .peer_certificates()
                .and_then(|c| c.first())
                .map(|peer| classify_peer(&policy, peer.as_ref()));
            Ok::<Option<PeerClass>, String>(class)
        });

        let connector = tokio_rustls::TlsConnector::from(client);
        let tcp = TcpStream::connect(addr).await.expect("connect");
        let name = ServerName::try_from("claudesk.invalid").expect("name");
        // Drive the client half; its own result is not the verdict (see above). Keep it alive
        // until the server decided, then drop it.
        let client_side = connector.connect(name, tcp).await;
        let verdict = tokio::time::timeout(std::time::Duration::from_secs(5), server)
            .await
            .map_err(|_| "server timed out".to_string())?
            .map_err(|e| e.to_string())?;
        drop(client_side);
        verdict
    }
}

#[cfg(test)]
mod tests {
    use super::test_support::{client_config, handshake, ClientAuth};
    use super::*;

    /// prime256v1 (P-256) OID, DER-encoded: 06 08 2A 86 48 CE 3D 03 01 07.
    const P256_OID: &[u8] = &[0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07];
    /// secp384r1 (P-384) OID: 06 05 2B 81 04 00 22.
    const P384_OID: &[u8] = &[0x06, 0x05, 0x2B, 0x81, 0x04, 0x00, 0x22];

    fn contains(hay: &[u8], needle: &[u8]) -> bool {
        hay.windows(needle.len()).any(|w| w == needle)
    }

    fn cert() -> LinkCert {
        LinkCert::generate(LinkIdentity::Dev).expect("generate")
    }

    #[test]
    fn generated_link_certificate_is_p256_never_p384() {
        let c = cert();
        assert!(
            contains(c.cert_der.as_ref(), P256_OID),
            "the certificate's key must be on P-256"
        );
        assert!(
            !contains(c.cert_der.as_ref(), P384_OID),
            "the certificate must carry no P-384 key"
        );
        // And the stored key itself loads only as P-256.
        rcgen::KeyPair::from_pkcs8_der_and_sign_algo(
            &PrivatePkcs8KeyDer::from(c.key_pkcs8.clone()),
            &rcgen::PKCS_ECDSA_P256_SHA256,
        )
        .expect("the key is a P-256 key");
    }

    #[test]
    fn link_cert_blob_round_trips_and_keeps_the_fingerprint() {
        let c = cert();
        let back = LinkCert::from_blob(&c.to_blob()).expect("from blob");
        assert_eq!(back.fingerprint, c.fingerprint);
        assert_eq!(back.cert_der, c.cert_der);
        assert_eq!(back.key_pkcs8, c.key_pkcs8);
        assert!(LinkCert::from_blob(b"not a blob").is_err());
    }

    #[test]
    fn fingerprint_hex_round_trips() {
        let c = cert();
        let hex = fingerprint_hex(&c.fingerprint);
        assert_eq!(hex.len(), 64);
        assert_eq!(parse_fingerprint_hex(&hex), Some(c.fingerprint));
        assert_eq!(parse_fingerprint_hex("zz"), None);
    }

    #[tokio::test]
    async fn verifier_refuses_a_client_with_no_certificate() {
        let server = cert();
        let phone = cert();
        let policy = Arc::new(PinPolicy::new(Some(phone.fingerprint)));
        let r = handshake(
            &server,
            policy,
            client_config(&server, ClientAuth::None, false),
        )
        .await;
        assert!(
            r.is_err(),
            "no client certificate must fail the HANDSHAKE (Ok(None) = it completed without one): {r:?}"
        );
    }

    #[tokio::test]
    async fn verifier_refuses_an_unpinned_certificate_outside_pairing() {
        let server = cert();
        let phone = cert();
        let stranger = cert();
        let policy = Arc::new(PinPolicy::new(Some(phone.fingerprint)));
        let r = handshake(
            &server,
            policy,
            client_config(&server, ClientAuth::Cert(&stranger), false),
        )
        .await;
        assert!(r.is_err(), "an unpinned certificate must fail: {r:?}");
    }

    #[tokio::test]
    async fn verifier_refuses_the_pinned_certificate_signed_with_another_key() {
        let server = cert();
        let phone = cert();
        let thief_key = cert();
        let policy = Arc::new(PinPolicy::new(Some(phone.fingerprint)));
        let r = handshake(
            &server,
            policy,
            client_config(
                &server,
                ClientAuth::CertWithKeyOf(&phone, &thief_key),
                false,
            ),
        )
        .await;
        assert!(
            r.is_err(),
            "the pinned certificate without its key must fail the signature check: {r:?}"
        );
    }

    #[tokio::test]
    async fn verifier_accepts_the_pinned_certificate_with_its_key() {
        let server = cert();
        let phone = cert();
        let policy = Arc::new(PinPolicy::new(Some(phone.fingerprint)));
        let r = handshake(
            &server,
            policy,
            client_config(&server, ClientAuth::Cert(&phone), false),
        )
        .await;
        assert_eq!(r, Ok(Some(PeerClass::Pinned)));
    }

    #[tokio::test]
    async fn verifier_refuses_a_tls12_only_client() {
        let server = cert();
        let phone = cert();
        let policy = Arc::new(PinPolicy::new(Some(phone.fingerprint)));
        let r = handshake(
            &server,
            policy,
            client_config(&server, ClientAuth::Cert(&phone), true),
        )
        .await;
        assert!(r.is_err(), "TLS 1.2 must be refused: {r:?}");
    }

    #[tokio::test]
    async fn pairing_mode_admits_an_unpinned_certificate_and_reports_its_fingerprint() {
        let server = cert();
        let new_phone = cert();
        let policy = Arc::new(PinPolicy::new(None));
        policy.set_pairing_open(true);
        let r = handshake(
            &server,
            policy,
            client_config(&server, ClientAuth::Cert(&new_phone), false),
        )
        .await;
        assert_eq!(
            r,
            Ok(Some(PeerClass::Pairing {
                cert_sha256: new_phone.fingerprint
            }))
        );
    }

    #[tokio::test]
    async fn pairing_mode_still_refuses_a_certificate_signed_with_another_key() {
        let server = cert();
        let new_phone = cert();
        let other = cert();
        let policy = Arc::new(PinPolicy::new(None));
        policy.set_pairing_open(true);
        let r = handshake(
            &server,
            policy,
            client_config(
                &server,
                ClientAuth::CertWithKeyOf(&new_phone, &other),
                false,
            ),
        )
        .await;
        assert!(
            r.is_err(),
            "pairing mode still proves key possession: {r:?}"
        );
    }

    /// The already-paired phone must stay authenticated while a pairing window is open (e.g. the
    /// operator re-pairs, or opened the sheet by mistake). Classifying pairing first would demote
    /// the real phone to a connection that accepts only `pair`.
    #[tokio::test]
    async fn pinned_phone_stays_pinned_while_pairing_is_open() {
        let server = cert();
        let phone = cert();
        let policy = Arc::new(PinPolicy::new(Some(phone.fingerprint)));
        policy.set_pairing_open(true);
        let r = handshake(
            &server,
            policy,
            client_config(&server, ClientAuth::Cert(&phone), false),
        )
        .await;
        assert_eq!(r, Ok(Some(PeerClass::Pinned)));
    }

    #[test]
    fn classify_peer_rejects_when_pairing_closed_after_the_handshake() {
        let phone = cert();
        let policy = PinPolicy::new(None);
        policy.set_pairing_open(true);
        policy.set_pairing_open(false);
        assert_eq!(
            classify_peer(&policy, phone.cert_der.as_ref()),
            PeerClass::Rejected
        );
    }
}
