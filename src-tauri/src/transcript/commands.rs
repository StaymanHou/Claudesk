//! M15 WP3 Phase 2 — the Tauri surface over [`super`]'s file IO.
//!
//! ⚠️ Deliberately thin. Per operator ruling **R-4**, Rust does file IO only and TypeScript
//! owns the verdict, so these commands return **raw lines** and never a decision. If a future
//! edit is tempted to add "…and tell me whether it chained" here, that is the fork R-4 closed
//! — the parse and the policy lookup belong on the TS side, where the single `resolvePolicy`
//! funnel already lives.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Manager, State};

use crate::cc_session::SessionRegistry;
use crate::config_store::profiles::ConfigTarget;

/// One transcript read: the lines, plus which file they came from.
///
/// The path is returned rather than kept backend-side because the caller uses it to key
/// "have I already fired for this turn?" — and a caller that cannot name the file it read
/// cannot tell two sessions in one project apart, which is the collapse Phase 1 set out to fix.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct TranscriptTail {
    /// Absolute path of the file read, or `None` when no transcript exists yet.
    pub path: Option<String>,
    /// Raw JSONL lines, oldest first. Empty when there is nothing to read.
    pub lines: Vec<String>,
}

/// Resolve the user's home directory.
///
/// ⚠️ Uses Tauri's resolver rather than `std::env::var("HOME")` so a sandboxed or relocated
/// home is honored consistently with the rest of the app.
fn home_dir(app: &AppHandle) -> Option<PathBuf> {
    app.path().home_dir().ok()
}

/// F-b F.29 — where transcripts live for a resolved [`ConfigTarget`]: `<home>/.claude` for the
/// default profile, the profile's own dir for a listed one. The target comes from the shared
/// `config_store::commands::live_config_target` (live profile first); an unlisted profile has no
/// target, so there is no root to read, rather than a guessed `~/.claude` that would read
/// ANOTHER profile's transcripts for the same directory.
pub(crate) fn transcript_root(home: &Path, target: ConfigTarget) -> PathBuf {
    match target {
        ConfigTarget::Default => super::default_config_root(home),
        ConfigTarget::Dir(dir) => dir,
    }
}

/// Choose which transcript file to read: the named session, else newest-modified.
///
/// ⚠️ **Extracted from [`transcript_tail`] at verify-codify so it can be TESTED.** The command
/// itself takes an `AppHandle` and is therefore unreachable from a unit test, which left the
/// selection rule — the part with actual branching, and the part the live run exercised — with
/// zero coverage. That is this repo's standing defect shape in miniature: *a mechanism correct
/// in itself behind a caller that nothing checks.*
///
/// ⚠️ The fallback is a real fallback, NOT a default: a named-but-missing session falls back to
/// newest-modified (a session whose file was rotated or never written must still be readable),
/// but a project with **no transcripts at all** returns `None` rather than a guess.
fn select_transcript(dir: &std::path::Path, session_id: Option<&str>) -> Option<PathBuf> {
    let named = session_id
        .filter(|s| !s.is_empty())
        .map(|s| dir.join(format!("{s}.jsonl")))
        .filter(|p| p.exists());
    match named {
        Some(p) => Some(p),
        None => super::list_transcripts(dir).into_iter().next(),
    }
}

/// M19 WP4 — whether the supervisor may read the transcript of `pty_session_id`: a session whose
/// agent lacks the `supervisor` cap may not. No session id, an unknown id, a login shell (no
/// agent) or a poisoned lock leave the pre-M19 behaviour unchanged (the read goes ahead as before
/// and the existing absent-case handling applies). Asked through `agent_caps`, never by comparing
/// the agent.
pub(crate) fn session_supervisable(
    registry: &Mutex<SessionRegistry>,
    pty_session_id: Option<&str>,
) -> bool {
    let Some(id) = pty_session_id else {
        return true;
    };
    match registry.lock().map(|r| r.agent_of(id)) {
        Ok(Ok(Some(agent))) => crate::agent::agent_caps(agent).supervisor,
        _ => true,
    }
}

/// Read the tail of a workspace's CC transcript.
///
/// `session_id` names the exact session when the caller has one (it now reaches the frontend
/// on every hook event — Phase 1). When it is `None` or names a file that does not exist, this
/// falls back to the project's **most recently modified** transcript.
///
/// ⚠️ **The fallback is a real fallback, not a default.** A workspace whose session predates
/// the `session_id` wiring, or which has not emitted a hook event yet, still needs to be
/// readable. But `None` is returned rather than a guess when the project has no transcripts at
/// all — an empty result the caller must handle, never a silently-wrong file.
///
/// `pty_session_id` is the Claudesk session the transcript belongs to; it selects the config
/// root by that session's LIVE profile (`config_store::commands::live_config_target`).
#[tauri::command]
pub fn transcript_tail(
    app: AppHandle,
    registry: State<'_, Mutex<SessionRegistry>>,
    project_path: String,
    session_id: Option<String>,
    pty_session_id: Option<String>,
) -> TranscriptTail {
    if crate::workspace_surfaces::refuse_remote(&project_path).is_err() {
        return TranscriptTail::default();
    }
    // M19 WP4 — the Rust mirror of `workspaceSurfaces`' `AGY.supervisor: false`: a session whose
    // agent has no `supervisor` cap gets no transcript (its supervisor never runs, and a CC
    // transcript dir is not its store). ⚠️ Only a KNOWN capless agent withholds: no session id, an
    // unknown id or a poisoned lock still read (`session_supervisable`'s doc).
    if !session_supervisable(&registry, pty_session_id.as_deref()) {
        return TranscriptTail::default();
    }
    let empty = TranscriptTail::default();
    let Some(home) = home_dir(&app) else {
        return empty;
    };
    let root = crate::config_store::commands::live_config_target(
        &app,
        &registry,
        Path::new(&project_path),
        pty_session_id.as_deref(),
    )
    .map(|target| transcript_root(&home, target));
    let Some(root) = root else {
        return empty;
    };
    let dir = super::transcript_dir_for(&root, Path::new(&project_path));
    let Some(target) = select_transcript(&dir, session_id.as_deref()) else {
        return empty;
    };

    // ⚠️ An IO error degrades to "no lines" rather than surfacing an error to a caller that
    // fires on a turn boundary: the supervisor's binding failure direction is WITHHOLDING
    // (ruling R-6 condition 2), and "no evidence" correctly produces no fire.
    let lines = super::read_tail(&target).unwrap_or_default();
    TranscriptTail {
        path: Some(target.to_string_lossy().into_owned()),
        lines,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // ⚠️ Imported HERE, not at the top under `#[cfg(test)]`: `hook_install`'s caller guard reads
    // this file's production text as everything before the FIRST `#[cfg(test)]`, so a test-only
    // import above the code would cut that text down to the imports and blind the guard.
    use crate::config_store::profiles::config_target;

    /// A do-nothing session, for registering ids in a test registry.
    struct Inert;
    impl crate::cc_session::CcSession for Inert {
        fn send_input(&self, _b: &[u8]) -> Result<(), crate::cc_session::CcError> {
            Ok(())
        }
        fn resize(&self, _c: u16, _r: u16) -> Result<(), crate::cc_session::CcError> {
            Ok(())
        }
        fn kill(&self) -> Result<(), crate::cc_session::CcError> {
            Ok(())
        }
        fn mark_ready(&self) {}
    }

    #[test]
    fn an_agent_without_the_supervisor_cap_gets_no_transcript() {
        // M19 WP4 — the Rust mirror of `AGY.supervisor: false`.
        let mut reg = SessionRegistry::new();
        let claude = reg.insert_for_test(|_| Box::new(Inert));
        let agy = reg.insert_agy_for_test(|_| Box::new(Inert));
        let registry = Mutex::new(reg);
        assert!(!session_supervisable(&registry, Some(&agy)));
        // Positive control + the unchanged pre-M19 cases.
        assert!(session_supervisable(&registry, Some(&claude)));
        assert!(session_supervisable(&registry, None));
        assert!(session_supervisable(&registry, Some("cc-unknown")));
    }

    // `config_target` and `live_or_stored_reference` are tested in `config_store/profiles.rs`,
    // where they live. This file keeps the one case that is its own: how a resolved target maps
    // to the TRANSCRIPT root (the default profile's transcripts sit under `~/.claude`).
    #[test]
    fn a_resolved_target_maps_to_its_transcript_root() {
        let home = Path::new("/h");
        let default = config_target(Ok(None), || panic!("the default reads no list"));
        assert_eq!(
            default.map(|t| transcript_root(home, t)),
            Some(PathBuf::from("/h/.claude"))
        );
        let listed = config_target(Ok(Some("neo".into())), || {
            Ok(vec![crate::config_store::profiles::Profile {
                name: "neo".into(),
                config_dir: PathBuf::from("/u/.config/claude-neo"),
                provenance: crate::config_store::profiles::Provenance::Adopted,
            }])
        });
        assert_eq!(
            listed.map(|t| transcript_root(home, t)),
            Some(PathBuf::from("/u/.config/claude-neo"))
        );
    }
    use std::path::Path;

    /// A fresh dir, removed when the guard drops. ⚠️ Never a fixed name in the shared temp dir: two
    /// runs of this suite at once deleted each other's files.
    fn tmpdir(name: &str) -> (tempfile::TempDir, PathBuf) {
        let guard = tempfile::Builder::new()
            .prefix(&format!("claudesk-transcript-cmd-{name}-"))
            .tempdir()
            .unwrap();
        let path = guard.path().to_path_buf();
        (guard, path)
    }

    #[test]
    fn a_named_session_wins_over_newest_modified() {
        // The disambiguator Phase 1 put on the wire is only useful if it actually STEERS the
        // read. Two sessions in one project is exactly the case `WorkspaceRegistry` cannot
        // tell apart by path, so "newest" would silently read the WRONG session's transcript.
        let (_guard, dir) = tmpdir("named");
        std::fs::write(dir.join("older.jsonl"), "{}\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("newer.jsonl"), "{}\n").unwrap();

        let picked = select_transcript(&dir, Some("older")).unwrap();
        assert!(
            picked.ends_with("older.jsonl"),
            "the NAMED session must win over the newest-modified one; got {picked:?}"
        );
    }

    #[test]
    fn falls_back_to_newest_when_the_named_session_has_no_file() {
        // A session whose file was rotated, or which has not written yet, must still be
        // readable — the fallback is what keeps the supervisor working on such a workspace.
        let (_guard, dir) = tmpdir("fallback");
        std::fs::write(dir.join("a.jsonl"), "{}\n").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("b.jsonl"), "{}\n").unwrap();

        let picked = select_transcript(&dir, Some("does-not-exist")).unwrap();
        assert!(picked.ends_with("b.jsonl"));
    }

    #[test]
    fn an_empty_session_id_is_treated_as_absent() {
        // ⚠️ `HookEvent.session_id` is `#[serde(default)]`, so a degraded payload yields "".
        // Joining that would probe `<dir>/.jsonl` — a file that never exists — and the
        // `.filter(exists)` would mask it. Pinned so the normalization stays deliberate.
        let (_guard, dir) = tmpdir("empty-id");
        std::fs::write(dir.join("only.jsonl"), "{}\n").unwrap();
        let picked = select_transcript(&dir, Some("")).unwrap();
        assert!(picked.ends_with("only.jsonl"));
    }

    #[test]
    fn no_transcripts_at_all_selects_nothing_rather_than_guessing() {
        // ⚠️ `None`, never a fabricated path. A caller that received a guess would read an
        // unrelated project's turn and could fire into it.
        let (_guard, dir) = tmpdir("none");
        assert!(select_transcript(&dir, Some("whatever")).is_none());
        assert!(select_transcript(&dir, None).is_none());
        assert!(select_transcript(Path::new("/no/such/dir"), None).is_none());
    }
}
