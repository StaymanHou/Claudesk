//! Projects from the phone: the listed ones, WHERE a new one may go, and making its folder.
//!
//! ⚠️ Two rules:
//! - **A path is only ever SHOWN to the phone** ([`shown`], operator 2026-12-26), never taken from
//!   it: the phone names a place by the opaque id the webview handed it. No path in a log line.
//! - **The places are derived, never configured** (operator, 2026-12-26: "When I'm away, how can I
//!   do anything on the Mac?"). A setting would be a step at the Mac.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::protocol::MAX_LINE_BYTES;
use crate::config_store::Project;

/// How many listed projects make their parent folder a place for new ones.
const MIN_SIBLINGS: usize = 2;
/// The longest new folder name, in characters.
pub const MAX_NAME_CHARS: usize = 100;

/// The folders a new project may be made in: every folder that directly holds at least
/// [`MIN_SIBLINGS`] of the listed LOCAL projects, most projects first (ties by path). With none,
/// the parent of the most recently opened local project. Folders that are gone are left out.
pub fn roots(projects: &[Project]) -> Vec<PathBuf> {
    let mut counted: Vec<(PathBuf, usize)> = Vec::new();
    let local = || {
        projects
            .iter()
            .filter(|p| !p.is_remote())
            .filter_map(|p| p.path.parent().map(|dir| (p, dir)))
            .filter(|(_, dir)| dir.is_dir())
    };
    for (_, dir) in local() {
        match counted.iter_mut().find(|(d, _)| d == dir) {
            Some((_, n)) => *n += 1,
            None => counted.push((dir.to_path_buf(), 1)),
        }
    }
    counted.retain(|(_, n)| *n >= MIN_SIBLINGS);
    counted.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    if counted.is_empty() {
        return local()
            .max_by_key(|(p, _)| p.last_opened_at)
            .map(|(_, dir)| vec![dir.to_path_buf()])
            .unwrap_or_default();
    }
    counted.into_iter().map(|(dir, _)| dir).collect()
}

/// The listed projects the phone may see: a local one whose folder is gone is left out. ⚠️ Only
/// left out: the picker REMOVES such a row, and says so on the Mac, where nobody is looking now.
pub fn present(projects: Vec<Project>) -> Vec<Project> {
    projects
        .into_iter()
        .filter(|p| p.is_remote() || p.path.exists())
        .collect()
}

/// Cut `message`'s lists from the end until its line is within the protocol's limit, and say so in
/// `truncated`. The longest list gives way first, so a short one beside it survives.
pub fn fit_line(message: &mut Map<String, Value>) {
    let mut over = line_bytes(message).saturating_sub(MAX_LINE_BYTES);
    while over > 0 {
        let Some(longest) = message
            .values_mut()
            .filter_map(Value::as_array_mut)
            .max_by_key(|l| l.len())
            .filter(|l| !l.is_empty())
        else {
            return;
        };
        while over > 0 {
            let Some(cut) = longest.pop() else { break };
            over = over.saturating_sub(cut.to_string().len() + 1); // its comma
        }
        message.insert("truncated".into(), true.into());
        over = line_bytes(message).saturating_sub(MAX_LINE_BYTES);
    }
}

fn line_bytes(message: &Map<String, Value>) -> usize {
    serde_json::to_vec(message).map_or(0, |v| v.len())
}

/// `path` as the phone shows it: `~/…` under `home`, else in full.
pub fn shown(home: Option<&Path>, path: &Path) -> String {
    match home.and_then(|h| path.strip_prefix(h).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}

/// `raw` as a folder name, or why not, in words for the phone.
pub fn folder_name(raw: &str) -> Result<&str, &'static str> {
    let name = raw.trim();
    if name.is_empty() {
        return Err("Give the project a name.");
    }
    if name.chars().count() > MAX_NAME_CHARS {
        return Err("That name is too long (100 characters at most).");
    }
    if name.starts_with('.') {
        return Err("A project name cannot start with a dot.");
    }
    if name.chars().any(char::is_control) {
        return Err("A project name must be one plain line.");
    }
    if name.contains(['/', ':']) {
        return Err("A project name cannot contain / or :.");
    }
    Ok(name)
}

const NOT_A_PLACE: &str = "That place is not in the list any more. Refresh it.";

/// The folders directly inside `root` (one of [`roots`]) that are not in `projects`, by name. No
/// hidden ones and no symlinks: a link's target may be anywhere.
pub fn unlisted_folders(projects: &[Project], root: &Path) -> Result<Vec<PathBuf>, String> {
    if !roots(projects).iter().any(|r| r == root) {
        return Err(NOT_A_PLACE.to_string());
    }
    let entries =
        std::fs::read_dir(root).map_err(|_| "Claudesk could not read that folder.".to_string())?;
    // By real path too: a project may be listed under another spelling of the same folder.
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let listed: std::collections::HashSet<PathBuf> = projects
        .iter()
        .filter(|p| !p.is_remote())
        .map(|p| real(&p.path))
        .collect();
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .filter(|p| !listed.contains(&real(p)))
        .collect();
    found.sort_by_cached_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    });
    Ok(found)
}

/// Make `name` directly inside `root`, which must be one of `allowed`. One `create_dir`, never
/// recursive: it fails on anything already there (a symlink too), so the folder returned is always
/// one THIS call made. That is what lets the caller trust it.
pub fn create_in(allowed: &[PathBuf], root: &Path, name: &str) -> Result<PathBuf, String> {
    let name = folder_name(name)?;
    if !allowed.iter().any(|r| r == root) {
        return Err("New projects cannot go there any more. Refresh the list.".to_string());
    }
    let made = root.join(name);
    match std::fs::create_dir(&made) {
        Ok(()) => Ok(made),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err("There is already something with that name there.".to_string())
        }
        Err(_) => Err("Claudesk could not make that folder.".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(path: &Path, opened: i64) -> Project {
        serde_json::from_value(serde_json::json!({
            "project_path": path,
            "last_opened_at": opened,
        }))
        .expect("project")
    }

    fn dirs(base: &Path, names: &[&str]) {
        for n in names {
            std::fs::create_dir_all(base.join(n)).expect("mkdir");
        }
    }

    #[test]
    fn roots_are_the_parents_of_two_or_more_local_projects_busiest_first() {
        let t = tempfile::tempdir().expect("tempdir");
        let b = t.path();
        dirs(
            b,
            &["few/a", "few/b", "many/a", "many/b", "many/c", "one/a"],
        );
        let mut ps: Vec<Project> = ["few/a", "few/b", "one/a", "many/a", "many/b", "many/c"]
            .iter()
            .map(|p| project(&b.join(p), 1))
            .collect();
        // Listed, but the folder that held them is gone.
        ps.push(project(&b.join("gone/a"), 9));
        ps.push(project(&b.join("gone/b"), 9));
        assert_eq!(roots(&ps), vec![b.join("many"), b.join("few")]);
    }

    #[test]
    fn with_no_shared_parent_the_latest_projects_parent_is_the_place() {
        let t = tempfile::tempdir().expect("tempdir");
        let b = t.path();
        dirs(b, &["x/a", "y/a"]);
        let ps = vec![project(&b.join("x/a"), 1), project(&b.join("y/a"), 2)];
        assert_eq!(roots(&ps), vec![b.join("y")]);
        assert!(roots(&[]).is_empty());
    }

    #[test]
    fn remote_rows_never_make_a_place() {
        let key = crate::config_store::remote_key("u@host", "/tmp/a");
        let row: Project = serde_json::from_value(serde_json::json!({
            "project_path": key, "last_opened_at": 5,
            "remote": {"host": "u@host", "path": "/tmp/a"},
        }))
        .expect("remote row");
        assert!(row.is_remote(), "positive control");
        assert!(roots(&[row]).is_empty());
    }

    #[test]
    fn a_project_whose_folder_is_gone_is_left_out_but_a_remote_one_never_is() {
        let t = tempfile::tempdir().expect("tempdir");
        dirs(t.path(), &["here"]);
        let remote: Project = serde_json::from_value(serde_json::json!({
            "project_path": crate::config_store::remote_key("u@host", "/tmp/a"),
            "last_opened_at": 5, "remote": {"host": "u@host", "path": "/tmp/a"},
        }))
        .expect("remote row");
        let here = project(&t.path().join("here"), 1);
        let gone = project(&t.path().join("gone"), 9);
        let kept = present(vec![gone, remote.clone(), here.clone()]);
        assert_eq!(
            kept.iter().map(|p| &p.path).collect::<Vec<_>>(),
            vec![&remote.path, &here.path],
            "in the order given"
        );
    }

    #[test]
    fn a_list_too_long_for_one_line_is_cut_from_its_end_and_says_so() {
        let list = |n: usize| -> Map<String, Value> {
            let items: Vec<Value> = (0..n)
                .map(|i| serde_json::json!({"project_id": format!("p-{i}"), "name": "想".repeat(50)}))
                .collect();
            serde_json::json!({
                "type": "projects", "items": items, "roots": [{"root_id": "r"}], "truncated": false
            })
            .as_object()
            .expect("object")
            .clone()
        };
        let mut short = list(10);
        fit_line(&mut short);
        assert_eq!(short, list(10), "nothing to cut");

        let whole = list(1000);
        assert!(line_bytes(&whole) > MAX_LINE_BYTES, "positive control");
        let mut cut = whole.clone();
        fit_line(&mut cut);
        assert!(line_bytes(&cut) <= MAX_LINE_BYTES);
        assert_eq!(cut["truncated"], true);
        assert_eq!(cut["roots"], whole["roots"]);
        let kept = cut["items"].as_array().expect("items");
        let all = whole["items"].as_array().expect("items");
        assert_eq!(kept[..], all[..kept.len()]);
        assert!(
            line_bytes(&cut) + 400 > MAX_LINE_BYTES,
            "no more than needed"
        );
    }

    #[test]
    fn the_folders_to_open_are_the_direct_unlisted_plain_ones_by_name() {
        let t = tempfile::tempdir().expect("tempdir");
        let b = t.path();
        dirs(
            b,
            &[
                "p/listed",
                "p/two",
                "p/beta/nested",
                "p/Alpha",
                "p/.hidden",
                "other/x",
            ],
        );
        std::fs::write(b.join("p/file"), "").expect("file");
        std::os::unix::fs::symlink(b.join("other"), b.join("p/link")).expect("symlink");
        std::os::unix::fs::symlink(b.join("p/two"), b.join("two-by-another-name"))
            .expect("symlink");
        let ps = vec![
            project(&b.join("p/listed"), 1),
            project(&b.join("p/gone"), 1), // the second project that makes `p` a place
            project(&b.join("two-by-another-name"), 1),
        ];
        assert_eq!(
            unlisted_folders(&ps, &b.join("p")),
            Ok(vec![b.join("p/Alpha"), b.join("p/beta")])
        );
        assert!(
            unlisted_folders(&ps, &b.join("other")).is_err(),
            "not a place"
        );
    }

    #[test]
    fn a_place_is_shown_from_the_home_folder() {
        let home = Some(Path::new("/Users/u"));
        for (path, want) in [
            ("/Users/u/Work/Tmp", "~/Work/Tmp"),
            ("/Users/u", "~"),
            ("/Users/u2/Work", "/Users/u2/Work"), // a longer name is not inside it
            ("/Volumes/disk/x", "/Volumes/disk/x"),
        ] {
            assert_eq!(shown(home, Path::new(path)), want);
        }
        assert_eq!(shown(None, Path::new("/a/b")), "/a/b");
    }

    #[test]
    fn names_are_trimmed_and_each_rule_refuses_in_its_own_words() {
        assert_eq!(folder_name("  my idea 想法 "), Ok("my idea 想法"));
        assert!(folder_name(&"é".repeat(100)).is_ok());
        for (bad, word) in [
            ("", "Give"),
            ("   ", "Give"),
            (&"é".repeat(101)[..], "too long"),
            (".x", "dot"),
            ("..", "dot"),
            ("../x", "dot"),
            ("a/b", "/ or :"),
            ("a:b", "/ or :"),
            ("a\nb", "one plain line"),
        ] {
            let why = folder_name(bad).expect_err(bad);
            assert!(why.contains(word), "{bad:?}: {why}");
        }
    }

    #[test]
    fn create_makes_one_folder_and_refuses_anything_already_there() {
        let t = tempfile::tempdir().expect("tempdir");
        let root = t.path().join("real");
        dirs(t.path(), &["real/taken", "elsewhere"]);
        let link = t.path().join("link");
        std::os::unix::fs::symlink(&root, &link).expect("symlink");
        std::os::unix::fs::symlink(t.path().join("elsewhere"), root.join("sly")).expect("symlink");
        let allowed = vec![link.clone()];

        // Through a symlinked root: made in the real one.
        assert_eq!(create_in(&allowed, &link, " idea "), Ok(link.join("idea")));
        assert!(root.join("idea").is_dir());
        for taken in ["taken", "idea", "sly"] {
            let why = create_in(&allowed, &link, taken).expect_err(taken);
            assert!(why.contains("already"), "{taken}: {why}");
        }
        assert!(create_in(&allowed, &link, "../out").is_err());
        assert!(!t.path().join("out").exists());
        // A folder that is not one of the places, even a real one.
        assert!(create_in(&allowed, &root, "x").is_err());
        assert!(!root.join("x").exists());
    }
}
