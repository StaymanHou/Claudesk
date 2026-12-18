//! The companion link's typed errors (`thiserror`, no `unwrap()` outside tests).
//!
//! ⚠️ A variant's `Display` must never carry an address, a fingerprint, a pairing code or a phone
//! label: these strings reach stderr and the Phone sheet (arch §H).

use thiserror::Error;

#[derive(Debug, Error)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum LinkError {
    /// Certificate or key generation failed (`rcgen`).
    #[error("could not generate the link certificate: {0}")]
    CertGen(String),
    /// A stored key blob or certificate could not be decoded.
    #[error("the stored link key is not in a readable format")]
    BadKeyBlob,
    /// rustls refused a configuration (it never sees a peer here).
    #[error("could not configure TLS: {0}")]
    Tls(String),
    /// A filesystem operation on the link's own files failed.
    #[error("could not access the link's files: {0}")]
    Io(#[from] std::io::Error),
    /// `link.json` could not be serialized.
    #[error("could not write the link settings: {0}")]
    Serialize(#[from] serde_json::Error),
}

impl From<rcgen::Error> for LinkError {
    fn from(e: rcgen::Error) -> Self {
        LinkError::CertGen(e.to_string())
    }
}

impl From<rustls::Error> for LinkError {
    fn from(e: rustls::Error) -> Self {
        LinkError::Tls(e.to_string())
    }
}
