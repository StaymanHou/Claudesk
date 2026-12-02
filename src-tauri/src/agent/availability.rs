//! M19 WP4 — whether each agent's CLI is usable on this machine (`arch/agent-clis.md` §G).
//!
//! The picker offers a basic-tier agent (`agy`) on a row only when its CLI is installed at a
//! version that reports what Claudesk depends on. Claude Code is never probed: Claudesk is
//! CC-first, and a missing `claude` is reported where it always has been, at spawn.
//!
//! ⚠️ **Resolved ONCE per app run, never per row.** The first reader runs the probe (a
//! `--version` exec, bounded by [`PROBE_TIMEOUT_MS`]) and every later reader gets the cached
//! answer; `lib.rs` starts that first read on a worker right after the login PATH is applied, so
//! the picker's one read usually finds it done. The probe runs on the process PATH, which
//! `env_path` set to the login shell's at `.setup()` (the same PATH the spawn uses).
//!
//! ⚠️ Never on the main thread: the probe spawns a process. The IPC command is `async` and waits
//! on a blocking worker (`sync_commands_do_not_block.rs` → `ASYNC_COMMANDS`).

use std::collections::BTreeMap;
use std::process::Command;
use std::sync::OnceLock;

use super::Agent;

/// How long one `--version` exec may take before the agent counts as unavailable.
pub const PROBE_TIMEOUT_MS: u64 = 5_000;

/// How Claudesk decides an agent's CLI is usable. A PROPERTY of the agent ([`super::AgentCli`]),
/// so this module never compares agents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Availability {
    /// Not probed: always offered (Claude Code, CC-first). A missing binary surfaces at spawn.
    Assumed,
    /// Offered only when `<binary> --version` runs and reports at least this `major.minor.patch`.
    VersionAtLeast(u32, u32, u32),
}

/// The first `major.minor.patch` in a `--version` output (`"1.5.22"`, `"agy 1.5.22 (abc)"`), or
/// `None` when there is none. Pre-release or build suffixes after the patch are ignored.
pub fn parse_version(output: &str) -> Option<(u32, u32, u32)> {
    output
        .split(|c: char| c.is_whitespace() || c == 'v')
        .find_map(|token| {
            let mut parts = token.split('.');
            let major = parts.next()?.parse().ok()?;
            let minor = parts.next()?.parse().ok()?;
            let patch_digits: String = parts
                .next()?
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            let patch = patch_digits.parse().ok()?;
            Some((major, minor, patch))
        })
}

/// Whether `agent` is usable, given a probe that returns `<binary> --version`'s stdout (or `None`
/// when the binary is missing, fails, or times out). Pure, so a test drives every row without a
/// real exec.
pub fn is_available(agent: Agent, probe: &dyn Fn(&str) -> Option<String>) -> bool {
    match agent.cli().availability {
        Availability::Assumed => true,
        Availability::VersionAtLeast(major, minor, patch) => probe(agent.cli().binary)
            .as_deref()
            .and_then(parse_version)
            .is_some_and(|found| found >= (major, minor, patch)),
    }
}

/// Every agent's availability, keyed by its wire value (what the IPC payload and the TS mirror
/// key on).
pub type AvailabilityMap = BTreeMap<&'static str, bool>;

/// [`is_available`] for every agent in [`Agent::ALL`].
pub fn resolve_all(probe: &dyn Fn(&str) -> Option<String>) -> AvailabilityMap {
    Agent::ALL
        .into_iter()
        .map(|agent| (agent.as_wire(), is_available(agent, probe)))
        .collect()
}

/// The real probe: `<binary> --version` on the process PATH, bounded and in its own process
/// group (`subprocess::run_captured`). Any failure (not found, non-zero, timeout) is `None`.
pub fn version_probe(binary: &str) -> Option<String> {
    let mut cmd = Command::new(binary);
    cmd.arg("--version");
    crate::subprocess::run_captured(cmd, "", PROBE_TIMEOUT_MS).ok()
}

/// The app's one cached answer (managed state).
#[derive(Default)]
pub struct AgentAvailability(OnceLock<AvailabilityMap>);

impl AgentAvailability {
    /// The cached map, probing on the first call. ⚠️ BLOCKS the caller while that first probe
    /// runs (concurrent first callers wait for the one probe): call it from a worker only.
    pub fn get_or_resolve(&self) -> &AvailabilityMap {
        self.0.get_or_init(|| resolve_all(&version_probe))
    }
}

/// The picker's one read of [`AgentAvailability`]: `{ "<wire>": bool }` for every agent.
#[tauri::command]
pub async fn agent_availability(
    state: tauri::State<'_, std::sync::Arc<AgentAvailability>>,
) -> Result<AvailabilityMap, String> {
    let state = std::sync::Arc::clone(&state);
    crate::blocking::on_blocking_worker("checking which agent CLIs are installed", move || {
        Ok(state.get_or_resolve().clone())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_version_reads_the_first_triple() {
        assert_eq!(parse_version("1.5.22\n"), Some((1, 5, 22)));
        assert_eq!(parse_version("agy 1.5.4 (abc123)"), Some((1, 5, 4)));
        assert_eq!(parse_version("v2.0.1-beta"), Some((2, 0, 1)));
        assert_eq!(parse_version("version 10.11.12+build"), Some((10, 11, 12)));
        assert_eq!(parse_version("no version here"), None);
        assert_eq!(parse_version("1.5"), None);
        assert_eq!(parse_version(""), None);
    }

    /// What [`probe_answering`] records: every binary it was asked about.
    type Asked = std::rc::Rc<std::cell::RefCell<Vec<String>>>;

    /// A probe that answers `out` for every binary and records what it was asked.
    fn probe_answering(out: Option<&'static str>) -> (impl Fn(&str) -> Option<String>, Asked) {
        let asked: Asked = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
        let log = std::rc::Rc::clone(&asked);
        (
            move |binary: &str| {
                log.borrow_mut().push(binary.to_string());
                out.map(str::to_string)
            },
            asked,
        )
    }

    #[test]
    fn claude_is_assumed_and_never_probed() {
        let (probe, asked) = probe_answering(None);
        assert!(is_available(Agent::Claude, &probe));
        assert!(asked.borrow().is_empty(), "{:?}", asked.borrow());
    }

    #[test]
    fn agy_needs_the_binary_at_the_minimum_version() {
        let cases: [(Option<&'static str>, bool); 7] = [
            (Some("1.5.22"), true),
            (Some("1.5.4"), true), // exactly the minimum
            (Some("2.0.0"), true),
            (Some("1.5.3"), false), // below
            (Some("1.4.99"), false),
            (Some("garbled"), false), // unparseable
            (None, false),            // missing, failed or timed out
        ];
        for (out, want) in cases {
            let (probe, asked) = probe_answering(out);
            assert_eq!(is_available(Agent::Agy, &probe), want, "{out:?}");
            assert_eq!(*asked.borrow(), vec![Agent::Agy.cli().binary.to_string()]);
        }
    }

    #[test]
    fn resolve_all_keys_every_agent_by_its_wire_value() {
        let (probe, _) = probe_answering(None);
        let map = resolve_all(&probe);
        assert_eq!(map.len(), Agent::ALL.len());
        assert_eq!(map.get(Agent::Claude.as_wire()), Some(&true));
        assert_eq!(map.get(Agent::Agy.as_wire()), Some(&false));
    }

    #[test]
    fn the_cache_probes_once() {
        let state = AgentAvailability::default();
        let calls = std::cell::Cell::new(0);
        let first = state
            .0
            .get_or_init(|| {
                calls.set(calls.get() + 1);
                resolve_all(&|_: &str| Some("1.5.22".into()))
            })
            .clone();
        // A second reader gets the cached map: the real probe (which would exec) never runs.
        assert_eq!(state.get_or_resolve(), &first);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn a_missing_binary_probes_as_none_without_panicking() {
        assert_eq!(
            version_probe("claudesk-no-such-binary-for-the-availability-test"),
            None
        );
    }
}
