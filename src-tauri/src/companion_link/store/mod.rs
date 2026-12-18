//! `link.json` (arch §C): the link's settings and pins, in its OWN file in the app-data dir, never
//! inside `settings.json`, so a malformed link file can never fail the settings deserialize.
//!
//! No secret lives here. The phone's certificate fingerprint is a pin, not a secret, and
//! Claudesk's private key is in the [`keystore::KeyStore`].
//!
//! ⚠️ Read TOLERANTLY: a corrupt or unknown-version file reads as **link off, unpaired**, with a
//! [`ResetReason`] the Phone sheet can show. It never fails the app's launch.

pub mod keystore;

use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::error::LinkError;
use super::identity::LinkIdentity;

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const LINK_FILE_NAME: &str = "link.json";

/// The only `link.json` version this build understands.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const LINK_FILE_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct PairedPhone {
    /// SHA-256 of the phone's certificate (DER), lowercase hex. A pin.
    pub cert_sha256: String,
    /// The phone's own label from its `pair` message. Shown on the sheet, never logged.
    pub label: String,
    /// Unix seconds.
    pub paired_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct TrustedNetwork {
    pub gateway_mac_sha256: String,
    pub subnet: String,
    pub label: String,
    pub trusted: bool,
}

/// The link's persisted state. Field defaults let an older or partial file read cleanly.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct LinkFile {
    #[serde(default = "current_version")]
    pub version: u32,
    #[serde(default)]
    pub enabled: bool,
    /// `0` = not chosen yet; [`read_link_file`] resolves it to the identity's default port.
    #[serde(default)]
    pub port: u16,
    /// Which key-store account holds Claudesk's key (`link-key-<generation>`). Advanced only when
    /// a rotation could not delete the current item (arch §C, delete-or-advance). Absent = 0.
    #[serde(default)]
    pub key_generation: u64,
    #[serde(default)]
    pub phone: Option<PairedPhone>,
    /// WP5's trusted Wi-Fi networks; always empty before WP5, kept for forward-compatibility.
    #[serde(default)]
    pub trusted_networks: Vec<TrustedNetwork>,
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn current_version() -> u32 {
    LINK_FILE_VERSION
}

impl LinkFile {
    /// The state with no file at all: off, unpaired, the identity's default port.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn default_for(identity: LinkIdentity) -> Self {
        LinkFile {
            version: LINK_FILE_VERSION,
            enabled: false,
            port: identity.default_port(),
            key_generation: 0,
            phone: None,
            trusted_networks: Vec::new(),
        }
    }
}

/// Why a `link.json` read fell back to off + unpaired. Shown on the Phone sheet in plain words.
#[derive(Debug, Clone, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum ResetReason {
    /// The file exists but is not valid JSON of the expected shape.
    Corrupt,
    /// A newer (or unknown) version wrote it.
    UnknownVersion(u32),
    /// The file exists but could not be read.
    Unreadable,
}

impl ResetReason {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn plain_words(&self) -> String {
        match self {
            ResetReason::Corrupt => {
                "The phone link settings were damaged, so the link was reset (off, no phone paired)."
                    .to_string()
            }
            ResetReason::UnknownVersion(v) => format!(
                "The phone link settings were written by a newer Claudesk (version {v}), so the link was reset (off, no phone paired)."
            ),
            ResetReason::Unreadable => {
                "The phone link settings could not be read, so the link is off.".to_string()
            }
        }
    }
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn link_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(LINK_FILE_NAME)
}

/// Read `link.json` tolerantly. Absent → the default (no reason). Any other failure → the default
/// plus the [`ResetReason`]. ⚠️ Every fallback is OFF + UNPAIRED: a damaged file can never leave
/// a listener up or a stale pin trusted.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn read_link_file(path: &Path, identity: LinkIdentity) -> (LinkFile, Option<ResetReason>) {
    let bytes = match std::fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return (LinkFile::default_for(identity), None)
        }
        Err(_) => {
            return (
                LinkFile::default_for(identity),
                Some(ResetReason::Unreadable),
            )
        }
    };
    let mut file: LinkFile = match serde_json::from_slice(&bytes) {
        Ok(f) => f,
        Err(_) => return (LinkFile::default_for(identity), Some(ResetReason::Corrupt)),
    };
    if file.version != LINK_FILE_VERSION {
        return (
            LinkFile::default_for(identity),
            Some(ResetReason::UnknownVersion(file.version)),
        );
    }
    if file.port == 0 {
        file.port = identity.default_port();
    }
    (file, None)
}

/// Write `link.json` atomically (a `0600` temp file in the same dir, then `rename`), so a crash
/// mid-write leaves the old file, never a half one.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn write_link_file(path: &Path, file: &LinkFile) -> Result<(), LinkError> {
    let bytes = serde_json::to_vec_pretty(file)?;
    write_atomic_0600(path, &bytes)
}

/// Shared by `link.json` and the dev key file: temp + `fsync` + `rename`, mode `0600`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub(crate) fn write_atomic_0600(path: &Path, bytes: &[u8]) -> Result<(), LinkError> {
    let dir = path.parent().ok_or_else(|| {
        LinkError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "path has no parent directory",
        ))
    })?;
    std::fs::create_dir_all(dir)?;
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let tmp = dir.join(format!(
        ".{}.tmp-{}",
        file_name.unwrap_or_else(|| "link".to_string()),
        std::process::id()
    ));
    {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn tmp() -> tempfile::TempDir {
        tempfile::tempdir().expect("tempdir")
    }

    #[test]
    fn link_file_absent_reads_as_off_unpaired_with_no_reason() {
        let dir = tmp();
        let (f, reason) = read_link_file(&link_file_path(dir.path()), LinkIdentity::Dev);
        assert_eq!(f, LinkFile::default_for(LinkIdentity::Dev));
        assert!(!f.enabled);
        assert!(f.phone.is_none());
        assert_eq!(f.port, 47824);
        assert_eq!(reason, None);
    }

    #[test]
    fn link_file_corrupt_reads_as_off_unpaired_with_a_reason() {
        let dir = tmp();
        let p = link_file_path(dir.path());
        std::fs::write(&p, b"{ not json").expect("write");
        let (f, reason) = read_link_file(&p, LinkIdentity::Prod);
        assert_eq!(f, LinkFile::default_for(LinkIdentity::Prod));
        assert_eq!(reason, Some(ResetReason::Corrupt));
        assert!(reason.expect("reason").plain_words().contains("reset"));
    }

    #[test]
    fn link_file_unknown_version_reads_as_off_unpaired_even_when_it_says_enabled_and_paired() {
        let dir = tmp();
        let p = link_file_path(dir.path());
        std::fs::write(
            &p,
            br#"{"version":2,"enabled":true,"port":5000,"phone":{"cert_sha256":"ab","label":"x","paired_at":1}}"#,
        )
        .expect("write");
        let (f, reason) = read_link_file(&p, LinkIdentity::Prod);
        assert!(!f.enabled, "an unknown version must not turn the link on");
        assert!(f.phone.is_none(), "an unknown version must not keep a pin");
        assert_eq!(reason, Some(ResetReason::UnknownVersion(2)));
    }

    #[test]
    fn link_file_absent_key_generation_reads_as_zero_and_port_zero_as_default() {
        let dir = tmp();
        let p = link_file_path(dir.path());
        std::fs::write(&p, br#"{"version":1,"enabled":true}"#).expect("write");
        let (f, reason) = read_link_file(&p, LinkIdentity::Dev);
        assert_eq!(reason, None);
        assert!(f.enabled);
        assert_eq!(f.key_generation, 0);
        assert_eq!(f.port, 47824);
        assert!(f.trusted_networks.is_empty());
    }

    #[test]
    fn link_file_round_trips_through_an_atomic_0600_write() {
        let dir = tmp();
        let p = link_file_path(dir.path());
        let mut f = LinkFile::default_for(LinkIdentity::Prod);
        f.enabled = true;
        f.key_generation = 3;
        f.phone = Some(PairedPhone {
            cert_sha256: "00".repeat(32),
            label: "placeholder-phone".into(),
            paired_at: 1_700_000_000,
        });
        write_link_file(&p, &f).expect("write");
        let (back, reason) = read_link_file(&p, LinkIdentity::Prod);
        assert_eq!(reason, None);
        assert_eq!(back, f);
        let mode = std::fs::metadata(&p).expect("meta").permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let leftovers: Vec<_> = std::fs::read_dir(dir.path())
            .expect("readdir")
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
            .collect();
        assert!(leftovers.is_empty(), "no temp file left behind");
    }
}
