//! `KeyStore`: where Claudesk's link key (its certificate + private key, as one blob) lives
//! (arch §C).
//!
//! - **prod** (`com.claudesk.app`): a generic-password item in the login Keychain, service
//!   `<identifier>.companion-link`, account `link-key-<generation>`. The Keychain ACL is keyed to
//!   the Developer-ID designated requirement, so the release reads it with no prompt across
//!   updates (WP1 1.3).
//! - **dev** (`com.claudesk.app.dev`): a `0600` file per generation in the dev app-data dir. A
//!   `tauri:dev` build is ad-hoc signed with a new cdhash every rebuild, so a Keychain item would
//!   prompt (or be refused) on every rebuild.
//!
//! ⚠️ **A read that fails is NOT "not found".** WP1 proved an ad-hoc build of the prod identity is
//! refused the release's item (`errSecAuthFailed`, -25293). If that refusal regenerated the key,
//! it would overwrite (or orphan) the pairing the operator made with the release. So a read has
//! THREE outcomes ([`KeyRead`]), and only `NotFound` ever leads to generating a key
//! ([`ensure_link_key`]). Reads run with user interaction disabled, so a failure is an error code,
//! never a dialog.
//!
//! ⚠️ **Rotation is delete-or-advance** ([`rotate`]): an ACL that refuses a read usually refuses
//! its delete too, so a rotation that could not delete moves to the next generation's account
//! name instead of wedging. The orphan is harmless (nothing reads it).

use std::path::PathBuf;
use std::sync::Mutex;

use super::LinkFile;

/// `errSecInteractionNotAllowed`: the keychain is locked (or would need to prompt). Retried on the
/// 5 s poll, because it clears by itself once the login keychain unlocks (arch §C).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const ERR_SEC_INTERACTION_NOT_ALLOWED: i32 = -25308;
/// `errSecItemNotFound`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub const ERR_SEC_ITEM_NOT_FOUND: i32 = -25300;

/// Why a key could not be read. Never carries key material.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum Unreadable {
    /// An OSStatus (Keychain) or errno (dev file).
    Os(i32),
    /// The item exists but its content is not a link-key blob.
    Corrupt,
}

impl Unreadable {
    /// True only for the transient locked-keychain code, which the poll retries by itself.
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn is_waiting_for_unlock(self) -> bool {
        self == Unreadable::Os(ERR_SEC_INTERACTION_NOT_ALLOWED)
    }

    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn plain_words(self) -> String {
        match self {
            Unreadable::Os(ERR_SEC_INTERACTION_NOT_ALLOWED) => {
                "waiting for the keychain to unlock".to_string()
            }
            Unreadable::Os(-25293) => {
                "this build is not allowed to read the key another Claudesk build made (error -25293)"
                    .to_string()
            }
            Unreadable::Os(code) => format!("the key store refused the read (error {code})"),
            Unreadable::Corrupt => "the stored key is damaged".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum KeyRead {
    Found(Vec<u8>),
    NotFound,
    Unreadable(Unreadable),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum KeyDelete {
    Deleted,
    NotFound,
    Refused(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum KeyStoreKind {
    Keychain,
    File,
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub trait KeyStore: Send + Sync {
    fn kind(&self) -> KeyStoreKind;
    fn read(&self, generation: u64) -> KeyRead;
    /// Create or replace the item for `generation`. `Err` carries the OS code.
    fn write(&self, generation: u64, blob: &[u8]) -> Result<(), i32>;
    fn delete(&self, generation: u64) -> KeyDelete;
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn account_name(generation: u64) -> String {
    format!("link-key-{generation}")
}

/// The outcome of making sure a key exists before a pairing or a listen.
#[derive(Debug, Clone, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum EnsuredKey {
    /// The stored blob (read, or just generated and written).
    Ready { blob: Vec<u8>, generated: bool },
    /// The read failed: NOTHING was generated or written, and no listener may bind.
    Unreadable(Unreadable),
    /// The key was not found, a new one was generated, but writing it failed.
    WriteFailed(i32),
}

/// Read the key for `generation`; generate one ONLY when it is not found.
///
/// ⚠️ `Unreadable` returns at once: never generate, never write, never delete. This is the rule
/// that keeps an ad-hoc build from clobbering the release's pairing (module docs).
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn ensure_link_key(
    store: &dyn KeyStore,
    generation: u64,
    generate: impl FnOnce() -> Option<Vec<u8>>,
) -> EnsuredKey {
    match store.read(generation) {
        KeyRead::Found(blob) => EnsuredKey::Ready {
            blob,
            generated: false,
        },
        KeyRead::Unreadable(why) => EnsuredKey::Unreadable(why),
        KeyRead::NotFound => {
            let Some(blob) = generate() else {
                return EnsuredKey::Unreadable(Unreadable::Corrupt);
            };
            match store.write(generation, &blob) {
                Ok(()) => EnsuredKey::Ready {
                    blob,
                    generated: true,
                },
                Err(code) => EnsuredKey::WriteFailed(code),
            }
        }
    }
}

/// What [`rotate`] did, for the caller's state + the sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub enum Rotation {
    /// The item was deleted (or was already gone); the generation is unchanged.
    Deleted,
    /// The delete was refused; `link.key_generation` moved to the next account name.
    Advanced { refused_code: i32 },
}

/// Unpair / Reset link key: drop the phone pin and retire Claudesk's key (arch §C).
///
/// Delete-or-advance: delete the current generation's item; if the delete is refused, advance
/// `key_generation` so the next pairing generates under a fresh account name. Mutates `link`
/// only; the caller writes `link.json`.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn rotate(store: &dyn KeyStore, link: &mut LinkFile) -> Rotation {
    link.phone = None;
    match store.delete(link.key_generation) {
        KeyDelete::Deleted | KeyDelete::NotFound => Rotation::Deleted,
        KeyDelete::Refused(code) => {
            link.key_generation = link.key_generation.saturating_add(1);
            Rotation::Advanced { refused_code: code }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// prod: the login Keychain
// ---------------------------------------------------------------------------------------------

/// Serializes every Keychain call: `SecKeychainSetUserInteractionAllowed` is PROCESS-global, so
/// two concurrent calls could re-enable interaction under each other.
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
static KEYCHAIN_LOCK: Mutex<()> = Mutex::new(());

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct KeychainKeyStore {
    service: String,
}

impl KeychainKeyStore {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn new(identifier: &str) -> Self {
        KeychainKeyStore {
            service: format!("{identifier}.companion-link"),
        }
    }

    /// Run `f` with Keychain user interaction disabled (restored on drop of the guard), under the
    /// process-wide lock. A failure to disable is reported as that OSStatus, and `f` is NOT run:
    /// a call that might prompt must not happen.
    fn without_interaction<T>(&self, f: impl FnOnce() -> T, on_err: impl FnOnce(i32) -> T) -> T {
        use security_framework::os::macos::keychain::SecKeychain;
        let _serial = KEYCHAIN_LOCK.lock().unwrap_or_else(|p| p.into_inner());
        match SecKeychain::disable_user_interaction() {
            Ok(_restore) => f(),
            Err(e) => on_err(e.code()),
        }
    }
}

impl KeyStore for KeychainKeyStore {
    fn kind(&self) -> KeyStoreKind {
        KeyStoreKind::Keychain
    }

    fn read(&self, generation: u64) -> KeyRead {
        use security_framework::passwords::{generic_password, PasswordOptions};
        let account = account_name(generation);
        self.without_interaction(
            || match generic_password(PasswordOptions::new_generic_password(
                &self.service,
                &account,
            )) {
                Ok(blob) => KeyRead::Found(blob),
                Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => KeyRead::NotFound,
                Err(e) => KeyRead::Unreadable(Unreadable::Os(e.code())),
            },
            |code| KeyRead::Unreadable(Unreadable::Os(code)),
        )
    }

    fn write(&self, generation: u64, blob: &[u8]) -> Result<(), i32> {
        use security_framework::passwords::set_generic_password;
        let account = account_name(generation);
        self.without_interaction(
            || set_generic_password(&self.service, &account, blob).map_err(|e| e.code()),
            Err,
        )
    }

    fn delete(&self, generation: u64) -> KeyDelete {
        use security_framework::passwords::delete_generic_password;
        let account = account_name(generation);
        self.without_interaction(
            || match delete_generic_password(&self.service, &account) {
                Ok(()) => KeyDelete::Deleted,
                Err(e) if e.code() == ERR_SEC_ITEM_NOT_FOUND => KeyDelete::NotFound,
                Err(e) => KeyDelete::Refused(e.code()),
            },
            KeyDelete::Refused,
        )
    }
}

// ---------------------------------------------------------------------------------------------
// dev: a 0600 file per generation
// ---------------------------------------------------------------------------------------------

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub struct FileKeyStore {
    dir: PathBuf,
}

impl FileKeyStore {
    // Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
    #[allow(dead_code)]
    pub fn new(dir: PathBuf) -> Self {
        FileKeyStore { dir }
    }

    pub fn path_for(&self, generation: u64) -> PathBuf {
        self.dir
            .join(format!("companion-{}.key", account_name(generation)))
    }
}

// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
fn errno_of(e: &std::io::Error) -> i32 {
    e.raw_os_error().unwrap_or(-1)
}

impl KeyStore for FileKeyStore {
    fn kind(&self) -> KeyStoreKind {
        KeyStoreKind::File
    }

    fn read(&self, generation: u64) -> KeyRead {
        match std::fs::read(self.path_for(generation)) {
            Ok(blob) => KeyRead::Found(blob),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => KeyRead::NotFound,
            Err(e) => KeyRead::Unreadable(Unreadable::Os(errno_of(&e))),
        }
    }

    fn write(&self, generation: u64, blob: &[u8]) -> Result<(), i32> {
        super::write_atomic_0600(&self.path_for(generation), blob).map_err(|e| match e {
            super::super::error::LinkError::Io(io) => errno_of(&io),
            _ => -1,
        })
    }

    fn delete(&self, generation: u64) -> KeyDelete {
        match std::fs::remove_file(self.path_for(generation)) {
            Ok(()) => KeyDelete::Deleted,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => KeyDelete::NotFound,
            Err(e) => KeyDelete::Refused(errno_of(&e)),
        }
    }
}

/// THE per-identity choice of key store (arch §C): the Keychain for the prod identifier, the
/// `0600` file for the dev one. Keyed on the identifier (via [`LinkIdentity`]), never on
/// `cfg(debug_assertions)`.
///
/// [`LinkIdentity`]: crate::companion_link::identity::LinkIdentity
// Un-wired until WP2 Phase 3 wires the link into the app (`lib.rs` `.setup()`).
#[allow(dead_code)]
pub fn key_store_for(identifier: &str, app_data_dir: PathBuf) -> std::sync::Arc<dyn KeyStore> {
    use crate::companion_link::identity::LinkIdentity;
    match LinkIdentity::from_identifier(identifier) {
        LinkIdentity::Prod => std::sync::Arc::new(KeychainKeyStore::new(identifier)),
        LinkIdentity::Dev => std::sync::Arc::new(FileKeyStore::new(app_data_dir)),
    }
}

// ---------------------------------------------------------------------------------------------
// test double
// ---------------------------------------------------------------------------------------------

/// A scripted in-memory store that records every write and delete, so a test can prove that a
/// path touched nothing.
#[cfg(test)]
pub struct FakeKeyStore {
    pub items: Mutex<std::collections::BTreeMap<u64, Vec<u8>>>,
    /// Generations whose read is refused with this outcome.
    pub unreadable: Mutex<std::collections::BTreeMap<u64, Unreadable>>,
    /// Generations whose delete is refused with this code.
    pub refuse_delete: Mutex<std::collections::BTreeMap<u64, i32>>,
    pub writes: Mutex<Vec<u64>>,
    pub deletes: Mutex<Vec<u64>>,
}

#[cfg(test)]
impl FakeKeyStore {
    pub fn new() -> Self {
        FakeKeyStore {
            items: Mutex::new(Default::default()),
            unreadable: Mutex::new(Default::default()),
            refuse_delete: Mutex::new(Default::default()),
            writes: Mutex::new(Vec::new()),
            deletes: Mutex::new(Vec::new()),
        }
    }

    fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
        m.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[cfg(test)]
impl KeyStore for FakeKeyStore {
    fn kind(&self) -> KeyStoreKind {
        KeyStoreKind::File
    }

    fn read(&self, generation: u64) -> KeyRead {
        if let Some(why) = Self::lock(&self.unreadable).get(&generation) {
            return KeyRead::Unreadable(*why);
        }
        match Self::lock(&self.items).get(&generation) {
            Some(b) => KeyRead::Found(b.clone()),
            None => KeyRead::NotFound,
        }
    }

    fn write(&self, generation: u64, blob: &[u8]) -> Result<(), i32> {
        Self::lock(&self.writes).push(generation);
        Self::lock(&self.items).insert(generation, blob.to_vec());
        Ok(())
    }

    fn delete(&self, generation: u64) -> KeyDelete {
        Self::lock(&self.deletes).push(generation);
        if let Some(code) = Self::lock(&self.refuse_delete).get(&generation) {
            return KeyDelete::Refused(*code);
        }
        match Self::lock(&self.items).remove(&generation) {
            Some(_) => KeyDelete::Deleted,
            None => KeyDelete::NotFound,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::companion_link::identity::LinkIdentity;
    use crate::companion_link::store::PairedPhone;

    fn paired_link() -> LinkFile {
        let mut l = LinkFile::default_for(LinkIdentity::Dev);
        l.phone = Some(PairedPhone {
            cert_sha256: "11".repeat(32),
            label: "placeholder-phone".into(),
            paired_at: 1,
        });
        l
    }

    #[test]
    fn unreadable_key_is_never_regenerated_or_written_and_the_item_stays_byte_identical() {
        let store = FakeKeyStore::new();
        let original = b"release-made-key-blob".to_vec();
        store
            .items
            .lock()
            .expect("lock")
            .insert(0, original.clone());
        store
            .unreadable
            .lock()
            .expect("lock")
            .insert(0, Unreadable::Os(-25293));

        let mut generated = false;
        let out = ensure_link_key(&store, 0, || {
            generated = true;
            Some(b"fresh".to_vec())
        });

        assert_eq!(out, EnsuredKey::Unreadable(Unreadable::Os(-25293)));
        assert!(!generated, "an unreadable key must not trigger generation");
        assert!(store.writes.lock().expect("lock").is_empty(), "no write");
        assert!(store.deletes.lock().expect("lock").is_empty(), "no delete");
        assert_eq!(
            store.items.lock().expect("lock").get(&0),
            Some(&original),
            "the stored item is byte-identical"
        );
    }

    #[test]
    fn not_found_key_is_generated_and_written_once() {
        let store = FakeKeyStore::new();
        let out = ensure_link_key(&store, 4, || Some(b"fresh".to_vec()));
        assert_eq!(
            out,
            EnsuredKey::Ready {
                blob: b"fresh".to_vec(),
                generated: true
            }
        );
        assert_eq!(*store.writes.lock().expect("lock"), vec![4]);
    }

    #[test]
    fn found_key_is_returned_without_generating() {
        let store = FakeKeyStore::new();
        store.items.lock().expect("lock").insert(0, b"k".to_vec());
        let out = ensure_link_key(&store, 0, || panic!("must not generate"));
        assert_eq!(
            out,
            EnsuredKey::Ready {
                blob: b"k".to_vec(),
                generated: false
            }
        );
        assert!(store.writes.lock().expect("lock").is_empty());
    }

    #[test]
    fn try_again_after_the_keychain_unlocks_finds_the_existing_key() {
        let store = FakeKeyStore::new();
        store.items.lock().expect("lock").insert(0, b"k".to_vec());
        store
            .unreadable
            .lock()
            .expect("lock")
            .insert(0, Unreadable::Os(ERR_SEC_INTERACTION_NOT_ALLOWED));

        let first = ensure_link_key(&store, 0, || None);
        let EnsuredKey::Unreadable(why) = first else {
            panic!("expected unreadable, got {first:?}");
        };
        assert!(why.is_waiting_for_unlock());

        store.unreadable.lock().expect("lock").clear(); // the keychain unlocked
        let second = ensure_link_key(&store, 0, || panic!("must not generate"));
        assert_eq!(
            second,
            EnsuredKey::Ready {
                blob: b"k".to_vec(),
                generated: false
            }
        );
        assert!(store.writes.lock().expect("lock").is_empty());
    }

    #[test]
    fn rotate_deletes_the_item_and_the_pin_and_keeps_the_generation() {
        let store = FakeKeyStore::new();
        store.items.lock().expect("lock").insert(0, b"k".to_vec());
        let mut link = paired_link();
        assert_eq!(rotate(&store, &mut link), Rotation::Deleted);
        assert!(link.phone.is_none());
        assert_eq!(link.key_generation, 0);
        assert!(store.items.lock().expect("lock").is_empty());
    }

    #[test]
    fn rotate_with_the_delete_refused_advances_the_generation_and_the_next_key_uses_the_new_name() {
        let store = FakeKeyStore::new();
        store
            .items
            .lock()
            .expect("lock")
            .insert(0, b"orphan".to_vec());
        store
            .unreadable
            .lock()
            .expect("lock")
            .insert(0, Unreadable::Os(-25293));
        store.refuse_delete.lock().expect("lock").insert(0, -25293);
        let mut link = paired_link();

        assert_eq!(
            rotate(&store, &mut link),
            Rotation::Advanced {
                refused_code: -25293
            }
        );
        assert!(link.phone.is_none());
        assert_eq!(link.key_generation, 1);

        let out = ensure_link_key(&store, link.key_generation, || Some(b"new".to_vec()));
        assert!(matches!(
            out,
            EnsuredKey::Ready {
                generated: true,
                ..
            }
        ));
        assert_eq!(*store.writes.lock().expect("lock"), vec![1]);
        assert_eq!(
            store.items.lock().expect("lock").get(&0),
            Some(&b"orphan".to_vec()),
            "the refused item is left as it was"
        );
        assert_eq!(account_name(1), "link-key-1");
    }

    #[test]
    fn identity_picks_the_keychain_for_prod_and_the_file_for_dev() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert_eq!(
            key_store_for("com.claudesk.app", dir.path().to_path_buf()).kind(),
            KeyStoreKind::Keychain
        );
        assert_eq!(
            key_store_for("com.claudesk.app.dev", dir.path().to_path_buf()).kind(),
            KeyStoreKind::File
        );
    }

    #[test]
    fn file_key_store_round_trips_by_generation_with_0600_and_reports_not_found() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FileKeyStore::new(dir.path().to_path_buf());
        assert_eq!(store.read(0), KeyRead::NotFound);
        store.write(0, b"blob0").expect("write");
        store.write(1, b"blob1").expect("write");
        assert_eq!(store.read(0), KeyRead::Found(b"blob0".to_vec()));
        assert_eq!(store.read(1), KeyRead::Found(b"blob1".to_vec()));
        let mode = std::fs::metadata(store.path_for(0))
            .expect("meta")
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
        assert_eq!(store.delete(0), KeyDelete::Deleted);
        assert_eq!(store.delete(0), KeyDelete::NotFound);
        assert_eq!(store.read(0), KeyRead::NotFound);
    }

    #[test]
    fn file_key_store_unreadable_file_is_unreadable_not_not_found() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().expect("tempdir");
        let store = FileKeyStore::new(dir.path().to_path_buf());
        store.write(0, b"blob0").expect("write");
        std::fs::set_permissions(store.path_for(0), std::fs::Permissions::from_mode(0o000))
            .expect("chmod");
        let r = store.read(0);
        std::fs::set_permissions(store.path_for(0), std::fs::Permissions::from_mode(0o600))
            .expect("chmod back");
        assert!(
            matches!(r, KeyRead::Unreadable(Unreadable::Os(_))),
            "a permission failure must not read as NotFound: {r:?}"
        );
    }
}
