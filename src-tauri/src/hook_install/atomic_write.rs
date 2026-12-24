//! The one write to a user's hooks file, shared by both registration formats (`~/.claude`'s
//! `settings.json` and the named-entry files).
//!
//! - **Atomic:** a temp beside the file, then a rename, so a crash leaves the live file whole.
//! - **Through a symlink** (paydown-2026-12-24 WP8, D7): a rename over a link would replace the
//!   link with a regular file and silently cut a dotfiles setup off. So the temp sits beside the
//!   link's TARGET and the rename lands there. A target that cannot be written is an error; the
//!   link is never replaced as a fallback.
//! - **The file's mode is kept.** These files can hold tokens, so the temp is never more
//!   readable than the file it replaces, not even for a moment.
//!
//! ⚠️ **No lock** (D8, accepted). Callers read, merge, then call this, so two Claudesks (dev and
//! prod) launching at the same moment can each read the old file, and the later rename drops the
//! earlier one's new entry until that one relaunches. The window is milliseconds and it heals by
//! itself. Distinct temp names only stop the two from sharing a temp.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// The most links followed before giving up (the kernel's own limit is 32).
const MAX_LINKS: usize = 32;

/// Replace `path`'s content with `bytes`. The temp is `<real file><tmp_suffix>`.
pub(super) fn replace_file(path: &Path, tmp_suffix: &str, bytes: &[u8]) -> io::Result<()> {
    let target = real_file(path)?;
    let mut tmp = target.as_os_str().to_owned();
    tmp.push(tmp_suffix);
    let tmp = PathBuf::from(tmp);
    let written = write_temp(&tmp, &target, bytes).and_then(|()| fs::rename(&tmp, &target));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

fn write_temp(tmp: &Path, target: &Path, bytes: &[u8]) -> io::Result<()> {
    let keep = match fs::metadata(target) {
        Ok(m) => Some(m.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        // A new file gets the usual mode (0666 less the umask).
        .mode(if keep.is_some() { 0o600 } else { 0o666 })
        .open(tmp)?;
    if let Some(keep) = keep {
        // Before the content, and the permission bits only.
        f.set_permissions(fs::Permissions::from_mode(keep.mode() & 0o777))?;
    }
    f.write_all(bytes)
}

/// The file `path` names once every symlink at its END is followed. A dangling link answers the
/// file it points at, which the write then creates. (`canonicalize` would refuse that one.)
fn real_file(path: &Path) -> io::Result<PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        match fs::read_link(&at) {
            Ok(to) => {
                // A relative target is relative to the link's own directory; `join` keeps an
                // absolute one as it is.
                at = at.parent().unwrap_or(Path::new("")).join(to);
            }
            // Not a link, or nothing there yet.
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::InvalidInput | io::ErrorKind::NotFound
                ) =>
            {
                return Ok(at)
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(format!(
        "too many symlinks at {}",
        path.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    fn mode(p: &Path) -> u32 {
        fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[test]
    fn a_symlink_stays_a_link_and_its_target_takes_the_content() {
        // An absolute link, a relative one, and a chain of the two, each across directories.
        let dir = TempDir::new().unwrap();
        let (dots, home) = (dir.path().join("dots"), dir.path().join("home"));
        fs::create_dir_all(&dots).unwrap();
        fs::create_dir_all(&home).unwrap();
        let target = dots.join("real.json");
        symlink(&target, home.join("absolute")).unwrap();
        symlink("../dots/real.json", home.join("relative")).unwrap();
        symlink("relative", home.join("chain")).unwrap();
        for name in ["absolute", "relative", "chain"] {
            fs::write(&target, "old").unwrap();
            let link = home.join(name);
            replace_file(&link, ".tmp", name.as_bytes()).unwrap();
            assert!(fs::symlink_metadata(&link).unwrap().is_symlink(), "{name}");
            assert_eq!(fs::read_to_string(&target).unwrap(), name);
        }
        assert!(fs::symlink_metadata(home.join("relative"))
            .unwrap()
            .is_symlink());
        assert_eq!(fs::read_dir(&dots).unwrap().count(), 1, "no temp left");
        assert_eq!(fs::read_dir(&home).unwrap().count(), 3, "no temp left");
    }

    #[test]
    fn a_dangling_link_creates_its_target_and_a_loop_is_an_error() {
        let dir = TempDir::new().unwrap();
        let link = dir.path().join("link");
        symlink("missing.json", &link).unwrap();
        replace_file(&link, ".tmp", b"new").unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read(dir.path().join("missing.json")).unwrap(), b"new");

        let round = dir.path().join("round");
        symlink("round", &round).unwrap();
        assert!(replace_file(&round, ".tmp", b"x").is_err());
    }

    #[test]
    fn an_unwritable_target_is_an_error_and_the_link_survives() {
        let dir = TempDir::new().unwrap();
        let store = dir.path().join("store");
        fs::create_dir(&store).unwrap();
        fs::write(store.join("real.json"), "old").unwrap();
        fs::set_permissions(&store, fs::Permissions::from_mode(0o555)).unwrap();
        let link = dir.path().join("link");
        symlink(store.join("real.json"), &link).unwrap();
        let result = replace_file(&link, ".tmp", b"new");
        fs::set_permissions(&store, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(result.is_err());
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&link).unwrap(), "old");
    }

    #[test]
    fn the_files_mode_is_kept_even_over_a_stale_temp() {
        let dir = TempDir::new().unwrap();
        let file = dir.path().join("f.json");
        for m in [0o600, 0o640, 0o644] {
            fs::write(&file, "old").unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(m)).unwrap();
            // A temp a crashed run left behind, readable by everyone.
            fs::write(dir.path().join("f.json.tmp"), "stale").unwrap();
            replace_file(&file, ".tmp", b"new").unwrap();
            assert_eq!(mode(&file), m, "{m:o}");
            assert_eq!(fs::read(&file).unwrap(), b"new");
        }
    }

    #[test]
    fn a_failed_write_leaves_no_temp() {
        let dir = TempDir::new().unwrap();
        let a_dir = dir.path().join("d");
        fs::create_dir(&a_dir).unwrap();
        fs::write(a_dir.join("inside"), "x").unwrap();
        assert!(
            replace_file(&a_dir, ".tmp", b"new").is_err(),
            "a rename over a directory fails"
        );
        assert!(!dir.path().join("d.tmp").exists());
    }
}
