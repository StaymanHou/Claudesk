//! M19 WP6 — registration in a hooks file whose root is an object of NAMED entries.
//!
//! `agy` reads `~/.gemini/config/hooks.json`, shaped `{ "<name>": { "<Event>": [ … ] }, … }`
//! (its built-in `hooks.md`: "each top-level key is a hook name"; entries for the same event are
//! merged across names). Claudesk owns exactly ONE name per identity (`claudesk` /
//! `claudesk-dev`, from [`crate::agent::HookRegistration::names`]), and touches nothing else.
//!
//! ## Invariants (`arch/agent-clis.md` §C)
//! - **Every other entry is byte-preserved.** The root is read as an ORDERED list of
//!   `(name, raw JSON text)` pairs ([`NamedRoot`]), never as a `serde_json::Value` (whose map
//!   sorts keys: this crate does not enable `preserve_order`). A foreign entry's text is written
//!   back exactly as read, at its original position.
//! - **Ours is replaced in place, never duplicated.** A stale entry (an older command form) is
//!   rewritten at its position; a duplicate key of our name (a hand edit) is folded into one.
//!   An identical entry is a no-op: no write at all.
//! - **Never clobber what we cannot read.** Invalid JSON, a root that is not an object, or OUR
//!   name holding something other than an object (at ANY of its occurrences), is an `Err`, and the file's bytes are left
//!   unchanged. (A foreign entry is never parsed, so its shape is never our business.)
//! - **Atomic, through a symlink, mode kept:** the shared [`super::atomic_write`], which also
//!   records the accepted race between two identities launching at once.
//! - **Uninstall removes only our name.** An absent file stays absent.
//!
//! The pure half ([`NamedRoot::merge`], [`NamedRoot::remove`], [`entry_value`]) runs with no
//! filesystem; [`install`] / [`uninstall`] take the file path, so tests run against a `TempDir`.
//! Resolving the real path, deploying the script and the launch gate live in `commands`.

use std::fmt;
use std::path::Path;

use serde::de::{Deserializer, MapAccess, Visitor};
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{json, Value};
use thiserror::Error;

use crate::agent::HookRegistration;

/// The sidecar temp's suffix for the atomic write. The temp is `<file>.<entry name><suffix>`,
/// so the dev and prod identities never share one (two launches at the same moment would
/// otherwise write the same temp).
const TMP_SUFFIX: &str = ".claudesk.tmp";

#[derive(Debug, Error)]
pub enum NamedHooksError {
    #[error("hooks file I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("hooks file is not valid JSON, or its root is not an object (left untouched): {0}")]
    Parse(#[from] serde_json::Error),
    #[error("hooks file entry \"{0}\" is not a JSON object (left untouched)")]
    EntryNotAnObject(String),
}

/// The file's root: its named entries in file order, each value kept as its raw JSON text.
#[derive(Debug, Default)]
pub struct NamedRoot(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for NamedRoot {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct RootVisitor;
        impl<'de> Visitor<'de> for RootVisitor {
            type Value = NamedRoot;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a JSON object of named hooks")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<NamedRoot, A::Error> {
                let mut entries = Vec::new();
                while let Some((name, raw)) = map.next_entry::<String, Box<RawValue>>()? {
                    entries.push((name, raw));
                }
                Ok(NamedRoot(entries))
            }
        }
        d.deserialize_map(RootVisitor)
    }
}

impl NamedRoot {
    /// Parse a hooks file's bytes. Anything but a JSON object is an `Err`.
    pub fn parse(bytes: &[u8]) -> Result<Self, NamedHooksError> {
        Ok(serde_json::from_slice(bytes)?)
    }

    /// Put `entry` under `name`: in place if the name is present (folding any duplicate key of
    /// it into the first), appended at the end if not. Returns whether anything changed; an
    /// identical single entry is no change. ⚠️ OUR name holding a non-object, at any occurrence,
    /// is refused: it is not something we wrote, so it is not ours to overwrite or fold away.
    pub fn merge(&mut self, name: &str, entry: &Value) -> Result<bool, NamedHooksError> {
        let positions: Vec<usize> = self.positions(name);
        let Some(&first) = positions.first() else {
            self.0.push((name.to_string(), raw_entry(entry)?));
            return Ok(true);
        };
        for &at in &positions {
            let value: Value = serde_json::from_str(self.0[at].1.get())?;
            if !value.is_object() {
                return Err(NamedHooksError::EntryNotAnObject(name.to_string()));
            }
        }
        let existing: Value = serde_json::from_str(self.0[first].1.get())?;
        if positions.len() == 1 && existing == *entry {
            return Ok(false);
        }
        self.0[first].1 = raw_entry(entry)?;
        let mut index = 0;
        self.0.retain(|(key, _)| {
            let keep = key != name || index == first;
            index += 1;
            keep
        });
        Ok(true)
    }

    /// Remove every entry named `name` (exact match). Returns whether anything was removed.
    pub fn remove(&mut self, name: &str) -> bool {
        let before = self.0.len();
        self.0.retain(|(key, _)| key != name);
        self.0.len() != before
    }

    /// The file's text: one entry per line pair, two-space indent, trailing newline. A foreign
    /// entry's value is its raw text, verbatim.
    pub fn to_text(&self) -> String {
        let mut out = String::from("{");
        for (i, (name, raw)) in self.0.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("\n  ");
            // A `String` always serializes; the fallback is unreachable but never panics.
            out.push_str(&serde_json::to_string(name).unwrap_or_else(|_| format!("{name:?}")));
            out.push_str(": ");
            out.push_str(raw.get());
        }
        if !self.0.is_empty() {
            out.push('\n');
        }
        out.push_str("}\n");
        out
    }

    /// The entry names, in file order.
    #[cfg(test)]
    pub fn names(&self) -> Vec<&str> {
        self.0.iter().map(|(name, _)| name.as_str()).collect()
    }

    /// The raw text of the first entry named `name`.
    #[cfg(test)]
    pub fn raw(&self, name: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, raw)| raw.get())
    }

    fn positions(&self, name: &str) -> Vec<usize> {
        self.0
            .iter()
            .enumerate()
            .filter(|(_, (key, _))| key == name)
            .map(|(i, _)| i)
            .collect()
    }
}

/// Our entry's raw text, pretty-printed and indented to sit one level inside the root.
fn raw_entry(entry: &Value) -> Result<Box<RawValue>, NamedHooksError> {
    let pretty = serde_json::to_string_pretty(entry)?;
    Ok(RawValue::from_string(pretty.replace('\n', "\n  "))?)
}

/// The command for one event (arch §C, WP6 P1): `<base> <Event> || true`. `base` is
/// `CLAUDESK_HOOK_SOCK='<sock>' /usr/bin/perl '<script>'` (the same form as the CC hook). The
/// event name is the script's `argv[1]`, so it prints its no-op before reading stdin; `|| true`
/// makes a missing or crashing script exit 0 (= allow, R-9).
pub fn event_command(base: &str, event: &str) -> String {
    format!("{base} {event} || true")
}

/// The entry Claudesk registers: one handler per event in `registration.events`, in the per-event
/// shape (grouped under its `matcher` when it has one, a flat list otherwise).
pub fn entry_value(registration: &HookRegistration, base: &str) -> Value {
    let mut entry = serde_json::Map::new();
    for spec in registration.events {
        let handler = json!({
            "type": "command",
            "command": event_command(base, spec.event),
            "timeout": registration.timeout_secs,
        });
        let list = match spec.matcher {
            Some(matcher) => json!([{ "matcher": matcher, "hooks": [handler] }]),
            None => json!([handler]),
        };
        entry.insert(spec.event.to_string(), list);
    }
    Value::Object(entry)
}

/// Read the file, or an empty root when it does not exist.
fn read_root(path: &Path) -> Result<NamedRoot, NamedHooksError> {
    match std::fs::read(path) {
        Ok(bytes) => NamedRoot::parse(&bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(NamedRoot::default()),
        Err(e) => Err(e.into()),
    }
}

/// The temp is named for the writing identity's entry (`name`).
fn write_root(path: &Path, name: &str, root: &NamedRoot) -> Result<(), NamedHooksError> {
    let suffix = format!(".{name}{TMP_SUFFIX}");
    super::atomic_write::replace_file(path, &suffix, root.to_text().as_bytes())?;
    Ok(())
}

/// Register `entry` under `name` in the hooks file at `path`. A missing file (and its missing
/// parent directories) is created; an up-to-date entry writes nothing.
pub fn install(path: &Path, name: &str, entry: &Value) -> Result<(), NamedHooksError> {
    let mut root = read_root(path)?;
    if root.merge(name, entry)? {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_root(path, name, &root)?;
    }
    Ok(())
}

/// Remove `name` from the hooks file at `path`. An absent file, or one without the name, is left
/// exactly as it is (and an absent file is never created).
pub fn uninstall(path: &Path, name: &str) -> Result<(), NamedHooksError> {
    if !path.exists() {
        return Ok(());
    }
    let mut root = read_root(path)?;
    if root.remove(name) {
        write_root(path, name, &root)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::{HookEventSpec, RegistrationNames};
    use tempfile::TempDir;

    /// A registration shaped like `agy`'s (built here, so the merge is tested without naming it).
    const EVENTS: &[HookEventSpec] = &[
        HookEventSpec {
            event: "PreInvocation",
            matcher: None,
        },
        HookEventSpec {
            event: "PreToolUse",
            matcher: Some("^ask_question$"),
        },
        HookEventSpec {
            event: "PostToolUse",
            matcher: Some("^ask_question$"),
        },
        HookEventSpec {
            event: "Stop",
            matcher: None,
        },
    ];
    const REG: HookRegistration = HookRegistration {
        file_from_home: ".x/config/hooks.json",
        script_resource: "resources/x.pl",
        prod: RegistrationNames {
            entry: "claudesk",
            script: "x.pl",
        },
        dev: RegistrationNames {
            entry: "claudesk-dev",
            script: "x-dev.pl",
        },
        events: EVENTS,
        timeout_secs: 5,
    };
    const BASE: &str =
        "CLAUDESK_HOOK_SOCK='/d/App Support/hook.sock' /usr/bin/perl '/d/App Support/x.pl'";
    const OLD_BASE: &str = "CLAUDESK_HOOK_SOCK=/d/hook.sock /usr/bin/perl /d/x.pl";

    /// A user's own hooks file: two named entries, a non-default indent, an `enabled` flag,
    /// keys deliberately NOT in sorted order (a sorting writer would reorder them).
    const USER_FILE: &str = r#"{
    "zz-lint": {
        "PostToolUse": [ { "matcher": "run_command", "hooks": [ { "command": "./lint.sh", "timeout": 10 } ] } ],
        "enabled": false
    },
    "aa-reminder": {"PreInvocation": [{"type": "command", "command": "./r.sh"}]}
}
"#;

    fn entry() -> Value {
        entry_value(&REG, BASE)
    }

    fn write(dir: &TempDir, text: &str) -> std::path::PathBuf {
        let p = dir.path().join("config").join("hooks.json");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
        p
    }

    fn parse_file(p: &Path) -> NamedRoot {
        NamedRoot::parse(&std::fs::read(p).unwrap()).unwrap()
    }

    #[test]
    /// The entry is the P1-confirmed per-event shape: flat for the matcher-less events, grouped
    /// under `^ask_question$` for the tool pair; `timeout` 5 (seconds); `<base> <Event> || true`.
    fn the_entry_has_the_per_event_shape_and_command_form() {
        let handler = |event: &str| {
            json!({
                "type": "command",
                "command": format!("{BASE} {event} || true"),
                "timeout": 5,
            })
        };
        let want = json!({
            "PreInvocation": [handler("PreInvocation")],
            "PreToolUse": [{ "matcher": "^ask_question$", "hooks": [handler("PreToolUse")] }],
            "PostToolUse": [{ "matcher": "^ask_question$", "hooks": [handler("PostToolUse")] }],
            "Stop": [handler("Stop")],
        });
        assert_eq!(entry(), want);
        // Exactly these four events; nothing else is registered.
        assert_eq!(entry().as_object().unwrap().len(), 4);
    }

    #[test]
    /// (i) An absent file is created, with its missing parent dirs, holding exactly our entry.
    fn i_an_absent_file_is_created_with_only_our_entry() {
        let d = TempDir::new().unwrap();
        let p = d.path().join(".x").join("config").join("hooks.json");
        assert!(!p.parent().unwrap().exists());
        install(&p, "claudesk", &entry()).unwrap();
        let root = parse_file(&p);
        assert_eq!(root.names(), ["claudesk"]);
        let ours: Value = serde_json::from_str(root.raw("claudesk").unwrap()).unwrap();
        assert_eq!(ours, entry());
        // The whole file is valid JSON (what `agy` parses).
        let _: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    }

    #[test]
    /// (ii) The user's entries are byte-preserved: the same raw text, in the same order, with
    /// ours appended after them.
    fn ii_the_users_entries_are_byte_preserved_in_order() {
        let d = TempDir::new().unwrap();
        let p = write(&d, USER_FILE);
        let before = NamedRoot::parse(USER_FILE.as_bytes()).unwrap();
        install(&p, "claudesk", &entry()).unwrap();
        let after = parse_file(&p);
        assert_eq!(after.names(), ["zz-lint", "aa-reminder", "claudesk"]);
        for name in ["zz-lint", "aa-reminder"] {
            assert_eq!(after.raw(name), before.raw(name), "{name} changed");
        }
        // And the text itself: each user entry's original bytes appear verbatim in the file.
        let text = std::fs::read_to_string(&p).unwrap();
        for name in ["zz-lint", "aa-reminder"] {
            assert!(text.contains(before.raw(name).unwrap()), "{name}: {text}");
        }
    }

    #[test]
    /// (iii) A stale Claudesk entry is replaced at its own position, never duplicated; a
    /// duplicate key of our name (a hand edit) folds into one.
    fn iii_a_stale_entry_is_replaced_in_place_never_duplicated() {
        let d = TempDir::new().unwrap();
        let stale = serde_json::to_string(&entry_value(&REG, OLD_BASE)).unwrap();
        let p = write(
            &d,
            &format!(r#"{{"a": {{}}, "claudesk": {stale}, "b": {{}}, "claudesk": {{}}}}"#),
        );
        install(&p, "claudesk", &entry()).unwrap();
        let root = parse_file(&p);
        assert_eq!(root.names(), ["a", "claudesk", "b"]);
        let ours: Value = serde_json::from_str(root.raw("claudesk").unwrap()).unwrap();
        assert_eq!(ours, entry());
        assert!(!std::fs::read_to_string(&p).unwrap().contains(OLD_BASE));
    }

    #[test]
    /// An up-to-date entry writes nothing: the bytes AND the mtime stay put (idempotent launch).
    fn an_up_to_date_entry_writes_nothing() {
        let d = TempDir::new().unwrap();
        let p = write(&d, USER_FILE);
        install(&p, "claudesk", &entry()).unwrap();
        let once = std::fs::read(&p).unwrap();
        let ino = std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&p).unwrap());
        install(&p, "claudesk", &entry()).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), once);
        // A rewrite renames a NEW file over the old one: the inode would change.
        assert_eq!(
            std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(&p).unwrap()),
            ino,
            "the second install rewrote the file"
        );
    }

    #[test]
    /// (iv) Invalid JSON, a non-object root, or OUR name holding a non-object is refused, and
    /// the file's bytes are unchanged.
    fn iv_an_unreadable_file_is_refused_and_left_byte_identical() {
        for text in [
            "{ not json",
            "",
            "[]",
            r#""claudesk""#,
            r#"{"claudesk": [1, 2]}"#,
            r#"{"x": {}, "claudesk": "on"}"#,
            // A later duplicate of our name counts too: folding it away would drop "on".
            r#"{"claudesk": {}, "claudesk": "on"}"#,
        ] {
            let d = TempDir::new().unwrap();
            let p = write(&d, text);
            let err = install(&p, "claudesk", &entry()).expect_err(text);
            assert!(
                matches!(
                    err,
                    NamedHooksError::Parse(_) | NamedHooksError::EntryNotAnObject(_)
                ),
                "{text}: {err}"
            );
            assert_eq!(std::fs::read_to_string(&p).unwrap(), text);
            let leftovers: Vec<_> = std::fs::read_dir(p.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().file_name())
                .collect();
            assert_eq!(leftovers, ["hooks.json"], "{text}");
        }
    }

    #[test]
    /// (v) Each identity owns ONE name, matched exactly: a dev install leaves `claudesk`
    /// untouched, a prod install leaves `claudesk-dev` untouched.
    fn v_each_identity_leaves_the_others_entry_untouched() {
        let d = TempDir::new().unwrap();
        let p = write(&d, "{}");
        let prod = entry_value(&REG, "PROD");
        let dev = entry_value(&REG, "DEV");
        install(&p, "claudesk", &prod).unwrap();
        let prod_raw = parse_file(&p).raw("claudesk").unwrap().to_string();
        install(&p, "claudesk-dev", &dev).unwrap();
        let root = parse_file(&p);
        assert_eq!(root.names(), ["claudesk", "claudesk-dev"]);
        assert_eq!(root.raw("claudesk").unwrap(), prod_raw);
        let dev_raw = root.raw("claudesk-dev").unwrap().to_string();
        // Prod again, with a changed command: only its own entry moves.
        install(&p, "claudesk", &entry_value(&REG, "PROD2")).unwrap();
        let root = parse_file(&p);
        assert_eq!(root.raw("claudesk-dev").unwrap(), dev_raw);
        assert!(root.raw("claudesk").unwrap().contains("PROD2"));
        // And uninstalling one identity leaves the other.
        uninstall(&p, "claudesk-dev").unwrap();
        assert_eq!(parse_file(&p).names(), ["claudesk"]);
    }

    #[test]
    /// (vi) Uninstall removes only its own name and leaves the rest byte-identical; on a file
    /// without the name it writes nothing; on an absent file it creates nothing.
    fn vi_uninstall_removes_only_ours_and_never_creates() {
        let d = TempDir::new().unwrap();
        let p = write(&d, USER_FILE);
        let before = NamedRoot::parse(USER_FILE.as_bytes()).unwrap();
        install(&p, "claudesk", &entry()).unwrap();
        uninstall(&p, "claudesk").unwrap();
        let after = parse_file(&p);
        assert_eq!(after.names(), ["zz-lint", "aa-reminder"]);
        for name in ["zz-lint", "aa-reminder"] {
            assert_eq!(after.raw(name), before.raw(name));
        }
        // Not ours to remove → the original bytes, untouched.
        let d2 = TempDir::new().unwrap();
        let p2 = write(&d2, USER_FILE);
        uninstall(&p2, "claudesk").unwrap();
        assert_eq!(std::fs::read_to_string(&p2).unwrap(), USER_FILE);
        // Absent → nothing created, not even the directory.
        let gone = d.path().join("nope").join("hooks.json");
        uninstall(&gone, "claudesk").unwrap();
        assert!(!gone.parent().unwrap().exists());
    }

    #[test]
    /// (v, the exact match) A name that is a PREFIX of another identity's never touches it, in
    /// either file order: a prod install with the dev entry FIRST does not overwrite it, and a
    /// prod uninstall leaves it. (Prefix-matching `remove`/`positions` mutants passed the
    /// tests before this one: Phase 3 verify-self.)
    fn v_a_prefix_name_never_matches_the_longer_one_in_either_order() {
        let d = TempDir::new().unwrap();
        let p = write(&d, "{}");
        install(&p, "claudesk-dev", &entry_value(&REG, "DEV")).unwrap();
        let dev_raw = parse_file(&p).raw("claudesk-dev").unwrap().to_string();
        install(&p, "claudesk", &entry_value(&REG, "PROD")).unwrap();
        let root = parse_file(&p);
        assert_eq!(root.names(), ["claudesk-dev", "claudesk"]);
        assert_eq!(root.raw("claudesk-dev").unwrap(), dev_raw);
        assert!(root.raw("claudesk").unwrap().contains("PROD"));
        uninstall(&p, "claudesk").unwrap();
        let root = parse_file(&p);
        assert_eq!(root.names(), ["claudesk-dev"]);
        assert_eq!(root.raw("claudesk-dev").unwrap(), dev_raw);
    }

    #[test]
    /// (vii) The write is atomic: every rewrite renames a NEW file over the old one, so the
    /// inode changes (a direct in-place write keeps it). Install and uninstall both.
    fn a_symlinked_hooks_file_stays_a_link_through_install_and_uninstall() {
        let d = TempDir::new().unwrap();
        let real = write(&d, USER_FILE);
        let link = d.path().join("link.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        install(&link, "claudesk", &entry()).unwrap();
        assert!(parse_file(&real).raw("claudesk").is_some());
        uninstall(&link, "claudesk").unwrap();
        assert!(parse_file(&real).raw("claudesk").is_none());
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    }

    #[test]
    fn vii_every_rewrite_replaces_the_file_by_rename() {
        let ino = |p: &Path| std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).unwrap());
        let d = TempDir::new().unwrap();
        let p = write(&d, USER_FILE);
        let seeded = ino(&p);
        install(&p, "claudesk", &entry()).unwrap();
        let installed = ino(&p);
        assert_ne!(installed, seeded, "install wrote the file in place");
        install(&p, "claudesk", &entry_value(&REG, OLD_BASE)).unwrap();
        let changed = ino(&p);
        assert_ne!(changed, installed, "a changed entry was written in place");
        uninstall(&p, "claudesk").unwrap();
        assert_ne!(ino(&p), changed, "uninstall wrote the file in place");
    }

    #[test]
    /// Each identity's temp is its own: `<file>.<name>.claudesk.tmp`, so a dev and a prod write
    /// at the same moment never share one.
    fn the_temp_is_named_for_the_writing_identity() {
        let d = TempDir::new().unwrap();
        let p = write(&d, USER_FILE);
        // Occupy prod's temp name with a DIRECTORY: a write through it must fail…
        std::fs::create_dir(p.with_file_name("hooks.json.claudesk.claudesk.tmp")).unwrap();
        assert!(install(&p, "claudesk", &entry()).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), USER_FILE);
        // …while dev's write, through its own temp, is unaffected.
        install(&p, "claudesk-dev", &entry()).unwrap();
        assert_eq!(
            parse_file(&p).names(),
            ["zz-lint", "aa-reminder", "claudesk-dev"]
        );
    }

    #[test]
    /// (vii) No temp is left beside the file.
    fn vii_the_write_leaves_no_tmp_behind() {
        let d = TempDir::new().unwrap();
        let p = write(&d, USER_FILE);
        install(&p, "claudesk", &entry()).unwrap();
        uninstall(&p, "claudesk").unwrap();
        let names: Vec<_> = std::fs::read_dir(p.parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names, ["hooks.json"]);
    }

    #[test]
    /// The written text round-trips through a plain JSON parser with the same value, for the
    /// empty root and a mixed one.
    fn the_written_text_is_valid_json() {
        let empty = NamedRoot::default();
        assert_eq!(empty.to_text(), "{}\n");
        let mut root = NamedRoot::parse(USER_FILE.as_bytes()).unwrap();
        root.merge("claudesk", &entry()).unwrap();
        let text = root.to_text();
        let v: Value = serde_json::from_str(&text).unwrap();
        let mut want: Value = serde_json::from_str(USER_FILE).unwrap();
        want["claudesk"] = entry();
        assert_eq!(v, want);
    }
}
