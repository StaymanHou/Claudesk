//! Project config store — durable persistence for the project list.
//!
//! Backs the VSCode-style Project Picker. The list lives as a flat JSON file at
//! `~/Library/Application Support/Claudesk/projects.json` (no DB, ≤100 entries;
//! see `docs/product/arch.md` §Persistence). Records keep every project until
//! the user explicitly deletes one — nothing auto-evicts.
//!
//! ## Layout
//! - **Pure store functions** ([`read_projects`], [`write_projects`],
//!   [`add_or_touch`], [`remove`]) take an injected `data_dir: &Path` so they are
//!   unit-testable against a `TempDir` with no Tauri runtime.
//! - **Tauri command wrappers** ([`commands`]) resolve the real app-data dir via
//!   `app_handle.path().app_data_dir()`, ensure it exists, and delegate to the
//!   pure functions. They are the only IPC surface.
//!
//! ## Durability
//! Writes are atomic: serialize → `projects.json.tmp` → `fs::rename`. A crash
//! mid-write leaves the live `projects.json` untouched (the half-written tmp is
//! discarded on next run). `rename` within one directory is atomic on macOS.
//!
//! ## ✅ The `#[allow(dead_code)]` ledger — CLOSED (M12 WP4c Phase 2, 2026-08-10)
//! Both attributed items have retired to their **named** consumers, which is the outcome
//! this ledger existed to force:
//!
//! - [`read_default_drive_mode`] — retired in **WP4b Phase 2** as predicted
//!   (`SessionRegistry::spawn` reads the mode to compose the CC spawn env).
//! - [`set_default_drive_mode`] — retired in **WP4c Phase 2** as predicted
//!   (`commands::project_set_default_drive_mode` is the picker cell's write path).
//!
//! `cargo clippy --all-targets -- -D warnings` now passes with **neither attribute
//! present**, which was the stated close condition — the passing run is the proof each item
//! has a real caller, not their deletion. **Both consumers arrived as named**, so neither
//! became the `is_unclean_on_disk` case (attributed on a predicted consumer that never
//! materialized, and rightly deleted rather than re-attributed).
//!
//! ⚠️ Kept as a closed record rather than deleted, because the *discipline* is what
//! transfers: attribute **per item** and name the consumer, never a module-wide
//! `#![allow(dead_code)]` (per `session_state/mod.rs:47`, where a blanket allow with an
//! expiry note masked a test-only helper sitting in production until code review caught it).
//! A future placeholder field in this module should re-open the ledger in this shape, and
//! delete the attribute the moment its named consumer lands.

pub mod commands;
pub mod profile_create;
pub mod profiles;
pub mod settings;

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::agent::{agent_caps, Agent};

/// Basename of the persisted project list within the app-data directory.
/// `pub(crate)` so the seed-once path resolution in [`commands`] uses this single
/// definition rather than its own mirror copy (Theme A dedup).
pub(crate) const PROJECTS_FILE: &str = "projects.json";
/// Sidecar temp file used for the atomic write-then-rename.
const PROJECTS_TMP_FILE: &str = "projects.json.tmp";

/// A single remembered project.
///
/// `path` serializes as `project_path` to match the frontend `RecentProject`
/// shape (`{ display_name, project_path }`) without a frontend type rename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Project {
    /// Absolute path to the project directory.
    #[serde(rename = "project_path")]
    pub path: PathBuf,
    /// Last-opened timestamp, unix epoch milliseconds. Drives recency ordering.
    pub last_opened_at: i64,
    /// M16.5 WP5 (5.7) — when this project's workspace last CLOSED, unix epoch ms. Stamped
    /// by [`touch_closed`] on a workspace close (`workspace_deregister`) and for every open
    /// workspace on a graceful quit. The picker sorts by it (falling back to
    /// `last_opened_at` when absent), because the operator ruled that *last closed* is the
    /// order that answers "what was I just working on?" — an open stamp says only which
    /// order the morning's workspaces were clicked in. Absent on records that predate it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_closed_at: Option<i64>,
    /// Display label; defaults to the directory basename when omitted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// Per-project override for the model the spawned CC session runs (M11.5 WP1).
    /// `None` = **inherit CC's own global default** — the pre-M11.5 behavior — and the
    /// key is omitted from disk entirely, so existing `projects.json` files and users
    /// who never touch the control are byte-for-byte unaffected.
    ///
    /// This was Claudesk's **first** per-project setting with a live read/write path.
    /// Written by `set_default_model`, read at spawn time by `SessionRegistry::spawn` and
    /// mapped to CC's `--model` by `build_agent_argv`.
    ///
    /// ⚠️ [`Self::default_drive_mode`] below is **also live as of M12 WP4b** — this comment
    /// used to call it a never-read placeholder, which is no longer true. The two are
    /// siblings in storage and divergent in consumption: this one ends in **argv**, that
    /// one in an **env var**. Do not reason from one to the other past the store layer.
    ///
    /// Stored **verbatim, unvalidated**. `claude --help` documents an open value set
    /// (an alias like `opus`, or a full ID like `claude-fable-5`), and an unusable value
    /// makes CC print its own precise in-session error — which knows about entitlements,
    /// not just existence. A Claudesk-side allowlist would be both less accurate and
    /// guaranteed to reject models released after this build. See the WP1 probe findings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    /// This project's workflow drive mode. **LIVE since M12 WP4b** — written by
    /// [`set_default_drive_mode`], read at spawn time by `SessionRegistry::spawn`.
    ///
    /// ⚠️ **Its consumption path differs from [`Self::default_model`]'s, and the
    /// difference is the whole point.** `default_model` terminates in **argv**
    /// (`--model`); this value has **no CLI flag and no argv destination**. It reaches
    /// CC as the `CLAUDESK_DRIVE_MODE` **environment variable**, which gates a
    /// `UserPromptSubmit` hook that emits an `additionalContext` line naming the mode —
    /// so `/session-restore` does not re-ask a question the operator already answered. ⚠️ That
    /// skip needs an explicit rule in the skill since 2026-11-02 (M16.5 WP5 5.8; see
    /// `arch/session-resumption.md` → "The drive-mode signal").
    /// Read `default_model` for the **storage** precedent only; the consumption analogy
    /// breaks at the point that matters (a WP sized on that analogy was mis-sized once
    /// already).
    ///
    /// Absent value → the var is **not set** → the hook is inert, which is the same
    /// mechanism that keeps a plain-terminal `claude` byte-identical. The value is also
    /// gated spawn-side on `workflow_features_enabled`; gate OFF likewise means "do not
    /// set the var". Claudesk never writes this mode into any `workflow-system/` file —
    /// see the WP4b WIP's task 4b.7 for why that mechanism was rejected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_drive_mode: Option<DriveMode>,
    /// M14 WP0 — whether the workflow **supervisor** may act on this project.
    ///
    /// ⚠️ **DEFAULTS TO `true`, AND THAT IS AN OPERATOR RULING, NOT A CONVENIENCE.** The
    /// supervisor ships ON and is opted OUT per project — consistent with the design prior
    /// `operator-helpful-friend-misfiring-as-offswitchable-setting` (default to the operator's
    /// benefit, off-switchable). A default-OFF would silently un-supervise the 9 of 20 projects
    /// that already carry a `default_drive_mode`, which is the opposite of the intent.
    ///
    /// ⚠️ **A `bool`, NOT an `Option<bool>` — deliberate.** `None`-means-ON would make "unset"
    /// and "explicitly on" indistinguishable on disk for no gain, and every read site would
    /// have to remember the polarity. With `#[serde(default = ...)]` an **absent key** and an
    /// **existing `projects.json` written before this shipped** both deserialize to `true`, so
    /// the upgrade is invisible.
    ///
    /// ⚠️ **The drive-mode blast-radius concern does NOT transfer here.** That value is an open
    /// string whose bad value fails serde and takes the *whole project list* down; this is a
    /// closed two-valued type, so a malformed entry cannot widen past this field. The failure
    /// direction still had to be pinned, and it is: absent → ON.
    ///
    /// ⚠️ **This is a THIRD, INDEPENDENT condition — it does not replace either existing one.**
    /// Supervision already requires the M10.9 gate ON **and** a stored `default_drive_mode`;
    /// this narrows further. Turning it off must never be confused with clearing the drive mode,
    /// which also disables the auto-resume announcement and the picker readout.
    ///
    /// ⚠️ Serialized **unconditionally** (no `skip_serializing_if`): the two values are equally
    /// meaningful, and omitting `true` would make a deliberate re-enable indistinguishable from
    /// a never-touched project when reading the file by hand.
    #[serde(default = "supervisor_enabled_default")]
    pub supervisor_enabled: bool,
    /// F-b — the name of the **profile** (a `CLAUDE_CONFIG_DIR`) this project spawns under.
    /// `None` = the built-in `"default"` profile (CC's own `~/.claude`), and the key is omitted
    /// from disk, so existing `projects.json` files are byte-for-byte unaffected — the
    /// [`Self::default_model`] storage precedent.
    ///
    /// ⚠️ **Stored as an unvalidated string, resolved AFTER the read** (by
    /// [`profiles::resolve`]). A name that no longer matches a listed profile must degrade THIS
    /// row to "missing" and refuse its spawn — it must never fail serde, which would take the
    /// whole project list down (the drive-mode blast radius).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// M17 WP2 — set when this row's CC session runs on **another Mac** over SSH
    /// (`arch/remote-workspaces.md` §A). `None` = an ordinary local project, and the key is
    /// omitted from disk, so every existing `projects.json` is byte-for-byte unaffected.
    ///
    /// ⚠️ **`remote.is_some()` IS the row kind** — there is deliberately no `kind` field, so
    /// there is one source of truth.
    ///
    /// ⚠️ **For a remote row, [`Self::path`] holds its [`remote_key`] (`ssh://host/abs/path`),
    /// NOT the remote path.** Every per-row IPC (`remove_project`, `record_open`, the model and
    /// drive-mode setters, `touch_closed`, the unclean flag) keys on `path`, so they all work for a
    /// remote row unchanged, and a remote row can never collide with a local directory of the same
    /// path string. [`add_remote`] enforces `path == remote_key(remote)` at insert.
    ///
    /// ⚠️ **Mutually exclusive with a non-default [`Self::profile`]** — a profile names a LOCAL
    /// `CLAUDE_CONFIG_DIR`. Rejected on write by [`add_remote`] and [`set_project_profile`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<RemoteTarget>,
    /// M19 — which agent CLI this row runs (`arch/agent-clis.md` §A). `None` = **Claude Code**,
    /// and the key is omitted from disk, so every pre-M19 `projects.json` is byte-for-byte
    /// unaffected. Only a non-Claude agent is ever written ([`set_project_agent`]).
    ///
    /// ⚠️ **An unvalidated string, like [`Self::profile`]**, NOT the closed `DriveMode` type. A
    /// value this build does not know must never fail serde and take the whole list down; it
    /// reads as Claude Code ([`Self::agent`], operator ruling M19 WP4). Never read the raw
    /// string: go through [`Self::agent`], then `agent_caps`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl Project {
    /// Whether this row's CC session runs on another host (M17). The one predicate every
    /// local-only consumer (the pruner, the announce stat, the editor root list) asks.
    pub fn is_remote(&self) -> bool {
        self.remote.is_some()
    }

    /// M19 — the read rule for [`Self::agent`] ([`Agent::from_stored`]): a known wire value →
    /// that agent; absent or unknown → Claude Code (unknown: operator ruling, M19 WP4).
    pub fn agent(&self) -> Agent {
        Agent::from_stored(self.agent.as_deref())
    }
}

/// M19 §A — the agent invariants, asked through the caps table (never a match on the agent):
/// a remote row needs an agent with the `remote` cap, and a non-default profile needs one with
/// the `profiles` cap (a profile is a `CLAUDE_CONFIG_DIR`, which only CC reads).
fn check_agent_invariants(project: &Project) -> Result<(), ConfigError> {
    let caps = agent_caps(project.agent());
    if project.is_remote() && !caps.remote {
        return Err(ConfigError::Invalid(
            "this agent runs only in a local project, not on a remote host".into(),
        ));
    }
    if !caps.profiles
        && project
            .profile
            .as_deref()
            .is_some_and(|p| p != profiles::DEFAULT_PROFILE)
    {
        return Err(ConfigError::Invalid(
            "this agent cannot use a profile: profiles are Claude Code config dirs".into(),
        ));
    }
    Ok(())
}

/// M17 WP2 — where a remote row's CC session runs (`arch/remote-workspaces.md` §A).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteTarget {
    /// An ssh destination as the operator typed it: `user@host` or a `~/.ssh/config` alias.
    pub host: String,
    /// An **absolute** path on the remote host.
    pub path: String,
}

impl RemoteTarget {
    /// This target's identity key — see [`remote_key`].
    pub fn key(&self) -> String {
        remote_key(&self.host, &self.path)
    }

    /// Re-check this target exactly as stored (M17 WP3): the host passes
    /// [`crate::remote_cmd::validate_host`] unchanged and the path is already in
    /// [`crate::remote_cmd::normalize_remote_path`]'s form. ⚠️ Every path from a stored row to an
    /// ssh argv goes through this, because a row can come from a hand-edited `projects.json`.
    pub fn validated(&self) -> Result<crate::remote_cmd::ValidTarget, String> {
        crate::remote_cmd::ValidTarget::new(&self.host, &self.path)
    }
}

/// The scheme prefix every remote identity key starts with. A local project path is always
/// absolute (`/…`), so no local key can start with it.
pub const REMOTE_KEY_PREFIX: &str = "ssh://";

/// **THE identity function for a remote workspace** (`arch/remote-workspaces.md` §A):
/// `ssh://<host><path>`. Every keyed store uses it — the project list, `WorkspaceRegistry`,
/// the unclean-exit flag, the announce map.
///
/// ⚠️ Never key a remote workspace by its bare path: `canonical_key` falls back to the raw
/// string, so a bare `/Users/x/proj` would collide with a local project at the same path.
pub fn remote_key(host: &str, path: &str) -> String {
    format!("{REMOTE_KEY_PREFIX}{host}{path}")
}

/// Whether `key` is a [`remote_key`]. Used by `canonical_key` to pass remote keys through
/// untouched rather than resolving them against the local disk.
pub fn is_remote_key(key: &str) -> bool {
    key.starts_with(REMOTE_KEY_PREFIX)
}

/// The inverse of [`remote_key`]: `ssh://<host><path>` → `(host, path)` (M17 WP4). The path
/// starts at the first `/` after the prefix; a host never contains one (`validate_host`'s
/// allow-list has no `/`). `None` for a local key, or a remote key with no path or no host.
pub fn split_remote_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix(REMOTE_KEY_PREFIX)?;
    let slash = rest.find('/')?;
    let (host, path) = rest.split_at(slash);
    (!host.is_empty()).then_some((host, path))
}

/// The `supervisor_enabled` default: **ON**.
///
/// ⚠️ A named fn rather than `#[serde(default)]`, because `bool`'s `Default` is `false` — the
/// wrong direction, and silently so: every pre-WP0 `projects.json` would deserialize to
/// "supervisor off" and the operator's whole rotation would stop being supervised with no UI
/// change to explain it. Pinned by `an_absent_supervisor_enabled_key_reads_as_on`.
fn supervisor_enabled_default() -> bool {
    true
}

/// The four workflow drive modes, serializing to **the exact vocabulary the workflow
/// skills read**: `stepping` · `orchestrated` · `autopilot` · `fsd`.
///
/// ⚠️ **Every rename here is load-bearing — do not "tidy" them into `rename_all`.**
/// Two of these four are NOT the kebab-case form of the variant name, so a
/// `rename_all = "kebab-case"` attribute (which is what this enum carried until M12
/// WP4b) silently emits `step-by-step` and `full-autopilot` — values **no skill
/// recognizes**. The consumer is external, so a wrong value is not a type error: the
/// hook's known-mode allowlist correctly rejects it and the feature does **nothing at
/// all** for that mode (measured: 0 bytes). Modes 1 and 4 shipped broken for exactly
/// that reason before this fix.
///
/// Authority, three independent sources in agreement: `transitions.md:165`
/// (*"drive_mode: stepping | orchestrated | autopilot | fsd"*),
/// `session-handoff/SKILL.md:75`'s writer template, and 29 real archive WIP files.
///
/// Per-variant `rename` is deliberate over `rename_all`: it puts each wire value on the
/// line you read when adding a 5th variant, so a new mode cannot inherit a derived shape
/// that happens to be wrong. Pinned by
/// `tests::drive_mode_serializes_to_these_literal_strings`, which asserts the literal
/// strings transcribed from `transitions.md` — **not** a round-trip through this
/// serializer, which would prove symmetry rather than correctness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DriveMode {
    #[serde(rename = "stepping")]
    StepByStep,
    #[serde(rename = "orchestrated")]
    Orchestrated,
    #[serde(rename = "autopilot")]
    Autopilot,
    #[serde(rename = "fsd")]
    FullAutopilot,
}

impl DriveMode {
    /// This mode's wire string (`"fsd"`), through the enum's own serde vocabulary: the ONE
    /// conversion (`CLAUDESK_DRIVE_MODE`, the remote session record and the picker's reconnect
    /// label all call it), so there is no second copy of the set.
    ///
    /// `None` cannot happen for a fieldless enum. If it ever does, the caller goes on with no
    /// mode, so it is logged rather than dropped silently (paydown WP8, M2.2). Not `expect`: a
    /// panic here would take down a spawn.
    pub fn wire(self) -> Option<String> {
        match serde_json::to_value(self) {
            Ok(serde_json::Value::String(wire)) => Some(wire),
            other => {
                eprintln!(
                    "[claudesk] drive mode {self:?} did not serialize to a string: {other:?}"
                );
                None
            }
        }
    }
}

/// Errors from the config store. IPC-facing wrappers map this to a `String`.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("config I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("config parse error: {0}")]
    Parse(#[from] serde_json::Error),
    /// A refused input (a taken name, an already-listed dir, a bad path) — the message is the
    /// whole user-facing text, so it carries no "config …" prefix.
    #[error("{0}")]
    Invalid(String),
    /// M19 — an agent wire value this build does not know, handed to the SETTER
    /// (`project_set_agent`). A stored unknown value is not an error: it reads as Claude Code
    /// ([`Agent::from_stored`], M19 WP4).
    #[error(
        "unknown agent \"{0}\" — this Claudesk runs {known}",
        known = crate::agent::known_agents()
    )]
    UnknownAgent(String),
}

/// Read the project list, ordered most-recently-opened first.
///
/// A missing file is normal on first run and returns an empty vec — not an
/// error. A present-but-malformed file returns [`ConfigError::Parse`] (we never
/// silently wipe a file we failed to understand).
pub fn read_projects(data_dir: &Path) -> Result<Vec<Project>, ConfigError> {
    let file = data_dir.join(PROJECTS_FILE);
    let bytes = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e.into()),
    };
    let mut projects: Vec<Project> = serde_json::from_slice(&bytes)?;
    sort_by_recency(&mut projects);
    Ok(projects)
}

/// Atomically persist the project list: serialize → `projects.json.tmp` →
/// `rename` over `projects.json`. The caller is responsible for ensuring
/// `data_dir` exists (the command wrappers do this).
pub fn write_projects(data_dir: &Path, projects: &[Project]) -> Result<(), ConfigError> {
    let tmp = data_dir.join(PROJECTS_TMP_FILE);
    let final_path = data_dir.join(PROJECTS_FILE);
    let json = serde_json::to_vec_pretty(projects)?;
    std::fs::write(&tmp, &json)?;
    std::fs::rename(&tmp, &final_path)?;
    Ok(())
}

/// Serializes every config read-modify-write in this process (paydown WP8).
///
/// ⚠️ **ONE lock for BOTH stores**, deliberately. A caller can legitimately touch
/// `projects.json` and `settings.json` in the same logical operation, and two locks invite a
/// lock-ordering bug for no benefit: these writes are sub-millisecond and uncontended in
/// practice, so the coarser lock costs nothing measurable and removes a whole failure class.
///
/// ⚠️ **In-process only, and that IS the whole surface.** A dev build and a prod build resolve
/// different `app_data_dir`s by bundle identity (`com.claudesk.app` vs `.dev`), so they never
/// share these files — cross-process locking would guard a collision that cannot happen. If that
/// isolation is ever removed, this becomes insufficient and needs a real file lock.
///
/// ⚠️ Poisoning is deliberately ignored (`unwrap_or_else(|e| e.into_inner())`): a panic mid-write
/// leaves the *file* intact because writes are atomic (tmp + rename), so the next writer's
/// read-modify-write is still correct. Refusing all further config writes because an unrelated
/// write panicked once would be a worse outcome than proceeding.
///
/// ⚠️ **THE LOCK GUARDS TWO DISTINCT FAILURES, AND THE SECOND IS WORSE THAN THE FILED ONE.**
/// Paydown WP8 was filed as a *lost update* (two writers clobber one another's field), and the
/// filing explicitly said "this is NOT a torn-write problem" because each write is atomic. That is
/// half right. Each write IS atomic — but **all writers of a store share ONE fixed tmp path**
/// (`settings.json.tmp` / `projects.json.tmp`), so two concurrent writers also race on the sidecar
/// itself: one `rename`s it away while the other is still writing to it, and the loser's write
/// fails outright with `ENOENT` rather than merely losing a field. Measured, not theorized —
/// removing this lock makes `settings::tests::concurrent_funnelled_writers_never_lose_a_field`
/// panic with `Io(NotFound)` from the writer thread, not just fail its field assertion.
/// So serializing here is what makes the atomic-write scheme actually atomic under concurrency.
/// A per-writer unique tmp name would fix the `ENOENT` half alone and leave the lost update.
static CONFIG_WRITE_LOCK: Mutex<()> = Mutex::new(());

fn config_write_guard() -> MutexGuard<'static, ()> {
    CONFIG_WRITE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// **THE funnel for every `projects.json` mutation.** Read → apply `mutate` → write, all while
/// holding [`CONFIG_WRITE_LOCK`], so no other config writer can interleave.
///
/// ⚠️ **THIS IS THE ONLY THING THAT MAY CALL [`write_projects`] outside a test**, and a guard in
/// `settings.rs`'s tests enforces that. The point is not merely the lock — it is that there is now
/// exactly ONE place to add serialization, validation, or a migration, instead of five call sites
/// each with its own read→write window. Before this, two mutators touching different fields
/// clobbered one another (reproduced deterministically in
/// `settings::tests::interleaved_field_writers_...`).
///
/// ⚠️ Standing lesson this implements: *"funnel every write of shared state through ONE function
/// and guard THAT"* (`docs/lessons/verify-self-tiers.md` §4) — banked from two shipped defects in
/// this repo, one a CRITICAL, where a correct mechanism sat behind a caller that bypassed it.
///
/// The closure returns a value so a mutator can report what it did (e.g. `add_or_touch`'s record)
/// without a second read.
pub(crate) fn update_projects<T>(
    data_dir: &Path,
    mutate: impl FnOnce(&mut Vec<Project>) -> Result<T, ConfigError>,
) -> Result<T, ConfigError> {
    let _guard = config_write_guard();
    let mut projects = read_projects(data_dir)?;
    let out = mutate(&mut projects)?;
    write_projects(data_dir, &projects)?;
    Ok(out)
}

/// **THE funnel for every `settings.json` mutation** — the `settings.rs` twin of
/// [`update_projects`], sharing the same lock. Lives here rather than in `settings.rs` so both
/// funnels and the lock they share are in one place; `settings.rs` calls it.
///
/// ⚠️ Same rule: this is the ONLY thing that may call `write_settings` outside a test.
pub(crate) fn update_settings<T>(
    data_dir: &Path,
    mutate: impl FnOnce(&mut settings::AppSettings) -> Result<T, ConfigError>,
) -> Result<T, ConfigError> {
    let _guard = config_write_guard();
    let mut current = settings::read_settings(data_dir)?;
    let out = mutate(&mut current)?;
    settings::write_settings(data_dir, &current)?;
    Ok(out)
}

/// Add a project if its path is new, or refresh `last_opened_at` if it already
/// exists. Paths are compared verbatim (the frontend supplies canonicalized
/// dialog/dir paths). Returns the resulting record. Persists the full list.
///
/// ⚠️ M17: a remote key (`ssh://…`) may only TOUCH an existing remote row. Creating one here would
/// mint a row with `path = ssh://…` but no `remote` target — a local row pointing nowhere. Remote
/// rows are created only by [`add_remote`], after the preflight.
pub fn add_or_touch(data_dir: &Path, path: PathBuf, now_ms: i64) -> Result<Project, ConfigError> {
    add_or_touch_with(data_dir, path, now_ms, None)
}

/// [`add_or_touch`], plus the M20 new-project sheet's `initial` settings (§S.2).
///
/// ⚠️ `initial` applies ONLY in the insert branch, inside this one `update_projects` closure,
/// and the candidate row passes [`check_agent_invariants`] before it is pushed: a refused
/// candidate writes nothing. On an existing row `initial` is IGNORED and the row is only
/// touched: the frontend's "is it listed?" is a routing hint read from a possibly stale list,
/// and letting `initial` overwrite here would turn a stale list into a silent settings reset.
pub fn add_or_touch_with(
    data_dir: &Path,
    path: PathBuf,
    now_ms: i64,
    initial: Option<&InitialSettings>,
) -> Result<Project, ConfigError> {
    update_projects(data_dir, |projects| {
        let record = if let Some(existing) = projects.iter_mut().find(|p| p.path == path) {
            existing.last_opened_at = now_ms;
            existing.clone()
        } else if is_remote_key(&path.to_string_lossy()) {
            return Err(ConfigError::Invalid(format!(
                "no remote project {} — add it with \"Add remote project…\"",
                path.display()
            )));
        } else {
            let mut project = Project {
                display_name: derive_display_name(&path),
                path,
                last_opened_at: now_ms,
                last_closed_at: None,
                default_model: None,
                default_drive_mode: None,
                // ⚠️ A NEWLY ADDED project is supervised, matching the absent-key default. Written
                // as the fn call rather than a bare `true` so the two can never drift apart —
                // this is the one place a literal would silently diverge from serde's default.
                supervisor_enabled: supervisor_enabled_default(),
                profile: None,
                remote: None,
                agent: None,
            };
            if let Some(initial) = initial {
                initial.apply_to(&mut project)?;
                check_agent_invariants(&project)?;
            }
            projects.push(project.clone());
            project
        };
        Ok(record)
    })
}

/// M17 WP2 — add a remote row, or refresh `last_opened_at` if one with the same
/// [`remote_key`] exists. Returns the resulting record. The ONLY creator of remote rows; the
/// command wrapper runs the §H preflight before calling it (WP2 Phase 2).
///
/// Store-level invariants (`arch/remote-workspaces.md` §A), enforced here so no caller can skip
/// them:
/// - `project.path == remote_key(remote)` — the row's key is its remote identity;
/// - no non-default `profile` (profiles are local `CLAUDE_CONFIG_DIR`s);
/// - the host and path pass [`RemoteTarget::validated`] as given (an allow-listed host with no
///   leading `-`; an absolute path already in normal form, so `/r/` and `/r` cannot both exist).
pub fn add_remote(
    data_dir: &Path,
    target: RemoteTarget,
    now_ms: i64,
) -> Result<Project, ConfigError> {
    let candidate = Project {
        display_name: derive_display_name(Path::new(&target.path)),
        path: PathBuf::from(target.key()),
        last_opened_at: now_ms,
        last_closed_at: None,
        default_model: None,
        default_drive_mode: None,
        supervisor_enabled: supervisor_enabled_default(),
        profile: None,
        remote: Some(target),
        agent: None,
    };
    check_remote_invariants(&candidate)?;
    update_projects(data_dir, |projects| {
        if let Some(existing) = projects.iter_mut().find(|p| p.path == candidate.path) {
            // The key matches but the stored row may be malformed (hand-edited, or a local row
            // that somehow carries the key) — re-check before touching, never "repair" silently.
            check_remote_invariants(existing)?;
            existing.last_opened_at = now_ms;
            return Ok(existing.clone());
        }
        projects.push(candidate.clone());
        Ok(candidate)
    })
}

/// The §A invariants of a remote row: its host and path pass [`RemoteTarget::validated`], its
/// `path` is its [`remote_key`], and it carries no non-default profile. A local row
/// (`remote: None`) always passes.
fn check_remote_invariants(project: &Project) -> Result<(), ConfigError> {
    let Some(target) = &project.remote else {
        return Ok(());
    };
    target.validated().map_err(ConfigError::Invalid)?;
    if project.path != Path::new(&target.key()) {
        return Err(ConfigError::Invalid(format!(
            "remote row key mismatch: path {} is not {}",
            project.path.display(),
            target.key()
        )));
    }
    if project
        .profile
        .as_deref()
        .is_some_and(|p| p != profiles::DEFAULT_PROFILE)
    {
        return Err(ConfigError::Invalid(
            "a remote project cannot use a profile: profiles are local config dirs".into(),
        ));
    }
    check_agent_invariants(project)
}

/// M16.5 WP5 (5.7) — stamp `last_closed_at = now_ms` on every listed project, in ONE
/// read-modify-write (a quit closes several workspaces at once). A path with no record is
/// skipped, not added: closing a workspace must never create a project.
///
/// ⚠️ Compared through [`crate::status_broadcaster::canonical_key`] on BOTH sides, unlike
/// [`add_or_touch`]'s verbatim match. The callers disagree on form: the quit teardown passes
/// the registry's canonical keys (`open_project_paths`), the workspace close passes the
/// frontend's string-normalized path, and the stored path is whatever the dialog gave. A
/// verbatim compare silently skipped any project stored through a symlink on quit. Two
/// records that resolve to the same directory are both stamped: both were closed.
pub fn touch_closed(data_dir: &Path, paths: &[PathBuf], now_ms: i64) -> Result<(), ConfigError> {
    use crate::status_broadcaster::canonical_key;
    if paths.is_empty() {
        return Ok(());
    }
    let closed: std::collections::HashSet<String> =
        paths.iter().map(|p| canonical_key(p)).collect();
    update_projects(data_dir, |projects| {
        for project in projects.iter_mut() {
            if closed.contains(&canonical_key(&project.path)) {
                project.last_closed_at = Some(now_ms);
            }
        }
        Ok(())
    })
}

/// Read one project's per-project CC model override (M11.5 WP1).
///
/// `Ok(None)` covers **both** "the project has no override" and "there is no record for
/// this path at all" — the caller ([`crate::cc_session::SessionRegistry::spawn`]) treats
/// them identically as *inherit CC's global default*, so distinguishing them would only
/// invite a spawn-blocking error path where none is wanted. A malformed `projects.json`
/// still surfaces as [`ConfigError::Parse`]; the spawn call site is what degrades that to
/// `None`, keeping "never block a spawn" a decision of the caller rather than a silent
/// swallow here.
///
/// Paths are compared verbatim, matching [`add_or_touch`] and [`remove`].
pub fn read_default_model(
    data_dir: &Path,
    project_path: &Path,
) -> Result<Option<String>, ConfigError> {
    let projects = read_projects(data_dir)?;
    Ok(projects
        .into_iter()
        .find(|p| p.path == project_path)
        .and_then(|p| p.default_model))
}

/// Set (or clear, with `None`) one project's CC model override, persisting the list.
///
/// Unlike [`read_default_model`], an unknown path IS an error: there is no record to
/// attach the value to, and silently doing nothing would present to the UI as a
/// successful write that vanishes on the next read.
///
/// A `Some` value is trimmed, and a blank string is normalized to `None` (= clear), so
/// whitespace can never become an argv token that CC would reject. Clearing removes the
/// key from disk rather than writing `null` — see [`Project::default_model`].
pub fn set_default_model(
    data_dir: &Path,
    project_path: &Path,
    model: Option<String>,
) -> Result<(), ConfigError> {
    update_projects(data_dir, |projects| {
        let target = projects
            .iter_mut()
            .find(|p| p.path == project_path)
            .ok_or_else(|| {
                ConfigError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no project record for {}", project_path.display()),
                ))
            })?;
        target.default_model = normalize_model(model);
        Ok(())
    })
}

/// Read one project's drive-mode override, or `None` if the project has no record or no
/// mode set. Mirrors [`read_default_model`]: an unknown path is **not** an error, because
/// the caller (spawn) treats "no override" and "no record" identically — both mean "set no
/// env var, leave the hook inert".
///
/// Paths are compared verbatim, matching [`add_or_touch`] and [`remove`].
///
/// ⚠️ Unlike the model override, the value is **typed** ([`DriveMode`]), so an
/// unrecognized on-disk string fails the read rather than reaching the caller — see
/// `tests::an_unknown_drive_mode_string_fails_the_whole_project_list` for that blast
/// radius. The spawn-side caller degrades a read error to `None` for exactly this reason.
///
/// ⚠️ **The `#[allow(dead_code)]` this fn carried was REMOVED at M12 WP4c Phase 2** — and it
/// should have gone at **WP4b Phase 2**, when its named consumer actually landed. The real
/// caller is `resolve_cc_spawn_env`'s argument in `cc_session/mod.rs` (the CC spawn path,
/// production code), so the attribute had been redundant for a whole WP while still *reading*
/// as "this is not called yet".
///
/// ⚠️ **That is the ledger's own failure mode, caught here rather than by the gate:** an
/// `#[allow(dead_code)]` that outlives its consumer is invisible to `clippy -D warnings` (it
/// suppresses precisely the warning that would flag it), so nothing fails when it goes stale
/// — it just quietly misinforms the next reader. Removing it is what makes clippy the guard
/// again: a fresh dead-code warning here now means the spawn path stopped reading the mode,
/// which would silently disable the whole drive-mode signal.
pub fn read_default_drive_mode(
    data_dir: &Path,
    project_path: &Path,
) -> Result<Option<DriveMode>, ConfigError> {
    let projects = read_projects(data_dir)?;
    Ok(projects
        .into_iter()
        .find(|p| p.path == project_path)
        .and_then(|p| p.default_drive_mode))
}

/// Set (or clear, with `None`) one project's drive mode, persisting the list.
///
/// Unlike [`read_default_drive_mode`], an unknown path IS an error — same reasoning as
/// [`set_default_model`]: there is no record to attach the value to, and silently doing
/// nothing would present to the UI as a successful write that vanishes on the next read.
///
/// Clearing removes the key from disk rather than writing `null` (via the field's
/// `skip_serializing_if`), so an unset mode is indistinguishable from a project that
/// predates the feature — which is what makes "absent → do not set the env var" a single
/// code path rather than two.
///
/// ⚠️ **Whole-file read-modify-write, like every other writer here.** `set_default_model`
/// and `add_or_touch` share this shape, and a concurrent pair of writers can lose one
/// update (`SURFACE-2026-08-03-PROJECTS-JSON-WRITERS-ARE-WHOLE-FILE-RMW`). This writer is
/// driven by an explicit picker-cell edit, so it is not co-triggered by the open click the
/// way the recency stamp is — but do not add a *reflexive* mode write to any open path
/// without reading that item first.
///
/// ⚠️ **The `#[allow(dead_code)]` this fn carried was REMOVED at M12 WP4c Phase 2**, when
/// `project_set_default_drive_mode` (`commands.rs`) became its real caller and put it on the
/// IPC surface. Per the ledger's own close condition, `cargo clippy --all-targets -D warnings`
/// passing with the attribute **absent** is what proves the consumer exists — its removal is
/// the evidence, not a tidy-up. Do not re-add it: a fresh dead-code warning here means the
/// command was unregistered from `lib.rs`'s invoke handler, which would silently break the
/// picker cell's write path.
pub fn set_default_drive_mode(
    data_dir: &Path,
    project_path: &Path,
    mode: Option<DriveMode>,
) -> Result<(), ConfigError> {
    update_projects(data_dir, |projects| {
        let target = projects
            .iter_mut()
            .find(|p| p.path == project_path)
            .ok_or_else(|| {
                ConfigError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no project record for {}", project_path.display()),
                ))
            })?;
        target.default_drive_mode = mode;
        Ok(())
    })
}

/// Set whether the workflow supervisor may act on `project_path` (M14 WP0).
///
/// ⚠️ Mirrors [`set_default_drive_mode`] exactly, including the **not-found is an error**
/// behavior: silently creating a record here would let a typo'd path write a setting that no
/// UI ever reads back, and the operator would see a toggle that appears to do nothing.
pub fn set_supervisor_enabled(
    data_dir: &Path,
    project_path: &Path,
    enabled: bool,
) -> Result<(), ConfigError> {
    update_projects(data_dir, |projects| {
        let target = projects
            .iter_mut()
            .find(|p| p.path == project_path)
            .ok_or_else(|| {
                ConfigError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no project record for {}", project_path.display()),
                ))
            })?;
        target.supervisor_enabled = enabled;
        Ok(())
    })
}

/// Read whether the supervisor may act on `project_path`.
///
/// ⚠️ **An unknown project reads as `true`, not `false`.** A project the store has never seen
/// is not an opted-out project — it is one the operator has not expressed a preference about,
/// and the ruled default is ON. Returning `false` here would make a missing record silently
/// disable supervision, which is the failure direction this whole field exists to avoid.
pub fn read_supervisor_enabled(data_dir: &Path, project_path: &Path) -> bool {
    read_projects(data_dir)
        .ok()
        .and_then(|projects| {
            projects
                .into_iter()
                .find(|p| p.path == project_path)
                .map(|p| p.supervisor_enabled)
        })
        .unwrap_or_else(supervisor_enabled_default)
}

/// F-b — one project's stored profile reference (`None` = the default profile, or no record).
/// Unresolved: pair with [`profiles::resolve`]. Errors propagate so the spawn can refuse on an
/// unreadable list rather than guess.
pub fn read_project_profile(
    data_dir: &Path,
    project_path: &Path,
) -> Result<Option<String>, ConfigError> {
    Ok(read_projects(data_dir)?
        .into_iter()
        .find(|p| p.path == project_path)
        .and_then(|p| p.profile))
}

/// F-b — set (or clear, with `None` / blank / `"default"`) one project's profile reference.
/// Clearing omits the key from disk. An unknown project path is an error (the
/// [`set_default_model`] rule). Whether the name is *listed* is the caller's check — the store
/// keeps whatever it is given, and resolution degrades an unlisted name per row.
pub fn set_project_profile(
    data_dir: &Path,
    project_path: &Path,
    profile: Option<String>,
) -> Result<(), ConfigError> {
    let normalized = normalize_profile(profile);
    update_projects(data_dir, |projects| {
        let target = projects
            .iter_mut()
            .find(|p| p.path == project_path)
            .ok_or_else(|| {
                ConfigError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no project record for {}", project_path.display()),
                ))
            })?;
        // M17 §A — a remote row runs under the remote's own `~/.claude`; a profile names a LOCAL
        // config dir. Clearing (normalized `None`) stays allowed: it is already the state.
        if target.is_remote() && normalized.is_some() {
            return Err(ConfigError::Invalid(
                "a remote project cannot use a profile: profiles are local config dirs".into(),
            ));
        }
        // M19 §A — an agent without the `profiles` cap cannot take one. Clearing stays allowed.
        if normalized.is_some() {
            let mut candidate = target.clone();
            candidate.profile = normalized.clone();
            check_agent_invariants(&candidate)?;
        }
        target.profile = normalized;
        Ok(())
    })
}

/// M19 — one project's agent, by the read rule ([`Project::agent`]): no record or no key →
/// Claude; an unknown stored value → Claude too (M19 WP4). Paths compare verbatim, like
/// every per-row read here. An unreadable list propagates, so the caller refuses rather than
/// guessing an agent.
pub fn read_project_agent(data_dir: &Path, project_path: &Path) -> Result<Agent, ConfigError> {
    match read_projects(data_dir)?
        .into_iter()
        .find(|p| p.path == project_path)
    {
        Some(project) => Ok(project.agent()),
        // No record names an agent, so the absent-key rule applies.
        None => Ok(Agent::from_stored(None)),
    }
}

/// M19 — set one project's agent. **Claude is stored as an ABSENT key**, so switching a row back
/// restores its byte-identical pre-M19 form; only a non-Claude agent is written. The §A
/// invariants are checked on the resulting row before it is written (an agent without the
/// `remote` or `profiles` cap is refused on a remote or profile row), so a refused set leaves
/// the file untouched. An unknown project path is an error (the [`set_default_model`] rule).
pub fn set_project_agent(
    data_dir: &Path,
    project_path: &Path,
    agent: Agent,
) -> Result<(), ConfigError> {
    update_projects(data_dir, |projects| {
        let target = projects
            .iter_mut()
            .find(|p| p.path == project_path)
            .ok_or_else(|| {
                ConfigError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("no project record for {}", project_path.display()),
                ))
            })?;
        let mut candidate = target.clone();
        candidate.agent = agent.to_stored().map(str::to_string);
        // M19 WP4 (operator, Phase 2 verify-human): the AGENT is the root choice, so picking one
        // without the `profiles` cap RESETS the row to the default profile in the same write,
        // rather than being refused by the profile it makes irrelevant. A remote row is still
        // refused (the `remote` cap, below): there is no setting to reset there.
        if !agent_caps(agent).profiles {
            candidate.profile = None;
        }
        check_agent_invariants(&candidate)?;
        *target = candidate;
        Ok(())
    })
}

/// Trim a model override, mapping blank to `None` (= inherit CC's default).
///
/// Pure so the blank-is-unset rule is unit-testable on its own and is guaranteed to be
/// the *same* rule the argv builder applies (`build_agent_argv` re-checks for defense in
/// depth against values written by an older build or hand-edited into the file).
fn normalize_model(model: Option<String>) -> Option<String> {
    model
        .map(|m| m.trim().to_string())
        .filter(|m| !m.is_empty())
}

/// Trim a profile reference, mapping blank and the default profile's name to `None` (= the
/// default profile, stored as an ABSENT key). Shared by [`set_project_profile`] and the M20
/// insert ([`InitialSettings`]) so the two can never disagree on what "default" means.
fn normalize_profile(profile: Option<String>) -> Option<String> {
    profile
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty() && s != profiles::DEFAULT_PROFILE)
}

/// M20 — the settings the new-project sheet chose for a folder that is not listed yet
/// (`arch/session-resumption.md` §S.2). Applied by [`add_or_touch_with`] **only when the row
/// is inserted**; an already-listed row ignores it.
///
/// Every field goes through the SAME normalization its per-field setter uses
/// ([`Agent::from_wire`] + [`Agent::to_stored`], [`normalize_profile`], [`normalize_model`];
/// the drive mode is already a closed type), so the sheet and the picker row cannot store the
/// same choice two ways.
///
/// ⚠️ One deliberate difference: [`set_project_agent`] RESETS a non-default profile when the
/// new agent lacks the `profiles` cap, but the insert does NOT. A sheet sends only the lines it
/// shows (`null` for a hidden one), so an agent without that cap arriving with a profile is a
/// caller bug, and [`check_agent_invariants`] REFUSES it rather than silently fixing it up.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InitialSettings {
    /// The agent's wire value (`"claude"` / `"agy"`); `None` = Claude Code.
    #[serde(default)]
    pub agent: Option<String>,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub drive_mode: Option<DriveMode>,
}

impl InitialSettings {
    /// Write these settings onto `project`, normalized. An unknown agent wire value is refused
    /// (the setter's strict parse), never stored and never read as Claude.
    fn apply_to(&self, project: &mut Project) -> Result<(), ConfigError> {
        project.agent = match self.agent.as_deref() {
            None => None,
            Some(wire) => Agent::from_wire(wire)
                .ok_or_else(|| ConfigError::UnknownAgent(wire.to_string()))?
                .to_stored()
                .map(str::to_string),
        };
        project.profile = normalize_profile(self.profile.clone());
        project.default_model = normalize_model(self.model.clone());
        project.default_drive_mode = self.drive_mode;
        Ok(())
    }
}

/// Remove a project by path. No-op (and not an error) if the path is absent.
/// Persists the resulting list.
pub fn remove(data_dir: &Path, path: &Path) -> Result<(), ConfigError> {
    // ⚠️ Goes through the funnel even though the original skipped the write when nothing
    // changed. The funnel always writes, so an absent path now rewrites the same ROWS — not
    // byte-identical: the read sorts by recency, so a file not already in recency order comes
    // back reordered. Not a behavior change for any reader. Keeping the
    // short-circuit would mean a second write path outside the funnel, which is the thing
    // this WP exists to remove.
    update_projects(data_dir, |projects| {
        projects.retain(|p| p.path != path);
        Ok(())
    })
}

/// Drop projects whose directory no longer exists on disk.
///
/// A project's folder can be deleted, renamed, or unmounted between sessions; such
/// an entry is a dead click in the picker. This reads the list, partitions it into
/// survivors (path still exists) and dropped (path gone), persists the survivors, and
/// returns the dropped records so the caller can name them in a toast.
///
/// Existence is tested with [`Path::exists`], which follows symlinks and treats any
/// stat error (including permission denied) as "does not exist". For the picker that
/// is the right call: an entry we cannot stat is one we cannot open either.
pub fn prune_missing(data_dir: &Path) -> Result<Vec<Project>, ConfigError> {
    // ⚠️ Like `remove`, this now always writes (the funnel does), where before it skipped the
    // write when nothing was dropped. The ROWS are identical in that case, but the bytes may not
    // be: the read sorts by recency, so the rewrite reorders a file not already in recency order.
    // Not a behavior change for any reader — and it buys a single write path.
    update_projects(data_dir, |projects| {
        // ⚠️ M17 — A REMOTE ROW IS NEVER PRUNED. Its `path` is an `ssh://` key that never exists
        // on the local disk, so without this exemption every remote row would be SILENTLY DELETED
        // on the next picker mount (research Risk 1, the highest-severity M17 item). The
        // exemption lives HERE, in the pruner, not in a caller, so no call path can skip it.
        // Pinned (mutation-proven) by `prune_missing_never_drops_a_remote_row`.
        let (kept, dropped): (Vec<Project>, Vec<Project>) = std::mem::take(projects)
            .into_iter()
            .partition(|p| p.is_remote() || p.path.exists());
        *projects = kept;
        Ok(dropped)
    })
}

/// Sort most-recently-opened first (descending `last_opened_at`).
fn sort_by_recency(projects: &mut [Project]) {
    projects.sort_by_key(|p| std::cmp::Reverse(p.last_opened_at));
}

/// Derive a display name from the directory basename. `None` only for paths with
/// no final component (e.g. `/`), in which case the frontend falls back to path.
fn derive_display_name(path: &Path) -> Option<String> {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn p(path: &str, ts: i64) -> Project {
        Project {
            path: PathBuf::from(path),
            last_opened_at: ts,
            last_closed_at: None,
            display_name: Some(
                Path::new(path)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .into_owned(),
            ),
            default_model: None,
            default_drive_mode: None,
            // The ruled default, so every pre-existing test keeps its original semantics.
            supervisor_enabled: supervisor_enabled_default(),
            profile: None,
            remote: None,
            agent: None,
        }
    }

    #[test]
    fn missing_file_reads_as_empty_vec() {
        let dir = TempDir::new().unwrap();
        let projects = read_projects(dir.path()).unwrap();
        assert!(projects.is_empty());
    }

    #[test]
    fn round_trip_write_then_read_is_equal() {
        let dir = TempDir::new().unwrap();
        let written = vec![p("/a/one", 100), p("/b/two", 200)];
        write_projects(dir.path(), &written).unwrap();
        let read = read_projects(dir.path()).unwrap();
        // read sorts by recency desc; compare against the same ordering.
        let mut expected = written.clone();
        expected.sort_by_key(|p| std::cmp::Reverse(p.last_opened_at));
        assert_eq!(read, expected);
    }

    #[test]
    fn list_is_ordered_recency_desc() {
        let dir = TempDir::new().unwrap();
        write_projects(
            dir.path(),
            &[p("/old", 100), p("/newest", 300), p("/mid", 200)],
        )
        .unwrap();
        let read = read_projects(dir.path()).unwrap();
        let order: Vec<i64> = read.iter().map(|p| p.last_opened_at).collect();
        assert_eq!(order, vec![300, 200, 100]);
    }

    #[test]
    fn malformed_file_is_an_error_not_a_wipe() {
        let dir = TempDir::new().unwrap();
        std::fs::write(dir.path().join(PROJECTS_FILE), b"{ not valid json").unwrap();
        let result = read_projects(dir.path());
        assert!(matches!(result, Err(ConfigError::Parse(_))));
        // The malformed file is left intact — we never silently overwrite it.
        let raw = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        assert_eq!(raw, b"{ not valid json");
    }

    #[test]
    fn add_existing_path_dedupes_and_updates_timestamp() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/repo/alpha"), 100).unwrap();
        add_or_touch(dir.path(), PathBuf::from("/repo/beta"), 150).unwrap();
        // Re-open alpha later.
        let touched = add_or_touch(dir.path(), PathBuf::from("/repo/alpha"), 300).unwrap();

        assert_eq!(touched.last_opened_at, 300);
        let projects = read_projects(dir.path()).unwrap();
        // No duplicate alpha.
        assert_eq!(projects.len(), 2);
        // Recency order: alpha (300) now ahead of beta (150).
        assert_eq!(projects[0].path, PathBuf::from("/repo/alpha"));
        assert_eq!(projects[0].last_opened_at, 300);
    }

    #[test]
    fn add_new_path_derives_display_name_from_basename() {
        let dir = TempDir::new().unwrap();
        let record = add_or_touch(dir.path(), PathBuf::from("/x/my-repo"), 100).unwrap();
        assert_eq!(record.display_name.as_deref(), Some("my-repo"));
    }

    #[test]
    fn remove_drops_entry_and_persists() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/repo/alpha"), 100).unwrap();
        add_or_touch(dir.path(), PathBuf::from("/repo/beta"), 200).unwrap();
        remove(dir.path(), Path::new("/repo/alpha")).unwrap();

        let projects = read_projects(dir.path()).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].path, PathBuf::from("/repo/beta"));
    }

    #[test]
    fn remove_absent_path_is_noop_not_error() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/repo/alpha"), 100).unwrap();
        // Removing something that isn't there must not error or change the file.
        remove(dir.path(), Path::new("/repo/ghost")).unwrap();
        let projects = read_projects(dir.path()).unwrap();
        assert_eq!(projects.len(), 1);
    }

    #[test]
    fn atomic_write_leaves_old_file_intact_when_rename_does_not_happen() {
        // Simulate a crash *after* the tmp is written but *before* the rename:
        // write a valid list, then write a fresh tmp by hand and assert the live
        // file is still the original (the rename is what commits the new state).
        let dir = TempDir::new().unwrap();
        let original = vec![p("/keep/me", 100)];
        write_projects(dir.path(), &original).unwrap();

        // Hand-write a tmp that, if a rename had happened, would replace the file.
        let doomed = serde_json::to_vec_pretty(&[p("/should/not/win", 999)]).unwrap();
        std::fs::write(dir.path().join(PROJECTS_TMP_FILE), &doomed).unwrap();

        // No rename occurred (crash) → the live file is still the original.
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read, original);
    }

    #[test]
    fn profile_absent_key_round_trips_byte_identical() {
        let dir = TempDir::new().unwrap();
        // A pre-F-b file: no `profile` key anywhere.
        let before = br#"[
  {
    "project_path": "/a",
    "last_opened_at": 2,
    "display_name": "a",
    "supervisor_enabled": true
  }
]"#;
        std::fs::write(dir.path().join(PROJECTS_FILE), before).unwrap();
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read[0].profile, None);
        write_projects(dir.path(), &read).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap(),
            before.to_vec()
        );
    }

    #[test]
    fn profile_an_unlisted_reference_does_not_fail_the_list_read() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join(PROJECTS_FILE),
            br#"[{"project_path":"/a","last_opened_at":1,"profile":"gone"},
                 {"project_path":"/b","last_opened_at":2}]"#,
        )
        .unwrap();
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(
            read_project_profile(dir.path(), Path::new("/a")).unwrap(),
            Some("gone".to_string())
        );
        assert_eq!(
            read_project_profile(dir.path(), Path::new("/b")).unwrap(),
            None
        );
    }

    #[test]
    fn profile_set_normalizes_default_and_blank_to_absent() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a", 1)]).unwrap();
        set_project_profile(dir.path(), Path::new("/a"), Some("neo".into())).unwrap();
        assert_eq!(
            read_project_profile(dir.path(), Path::new("/a")).unwrap(),
            Some("neo".into())
        );
        for clear in [None, Some("".to_string()), Some(" default ".to_string())] {
            set_project_profile(dir.path(), Path::new("/a"), Some("neo".into())).unwrap();
            set_project_profile(dir.path(), Path::new("/a"), clear.clone()).unwrap();
            let raw =
                String::from_utf8(std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap()).unwrap();
            assert!(
                !raw.contains("\"profile\""),
                "{clear:?} left the key on disk"
            );
        }
        assert!(set_project_profile(dir.path(), Path::new("/nope"), Some("neo".into())).is_err());
    }

    // ── M19 WP2: the agent field ────────────────────────────────────────────────────────────
    // ⚠️ These tests build the non-Claude value through `Agent::from_wire(AGENT_AGY)` / the
    // const, never a bare literal: the caller guard confines that literal to `agent/`, and test
    // code is exempt only because it is test code, not because the habit is good.

    fn agy() -> Agent {
        Agent::from_wire(crate::agent::AGENT_AGY).unwrap()
    }

    #[test]
    fn agent_absent_key_round_trips_byte_identical() {
        // (a) A pre-M19 file: no `agent` key anywhere.
        let dir = TempDir::new().unwrap();
        let before = br#"[
  {
    "project_path": "/a",
    "last_opened_at": 2,
    "display_name": "a",
    "supervisor_enabled": true
  }
]"#;
        std::fs::write(dir.path().join(PROJECTS_FILE), before).unwrap();
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read[0].agent, None);
        assert_eq!(read[0].agent(), Agent::Claude);
        write_projects(dir.path(), &read).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap(),
            before.to_vec()
        );
    }

    #[test]
    fn agent_an_unknown_value_reads_as_claude_and_never_breaks_the_list() {
        // (b) The blast-radius rule: the drive mode's closed type would fail serde here. M19 WP4
        // (operator ruling): the unknown row reads as Claude Code instead of being refused.
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join(PROJECTS_FILE),
            br#"[{"project_path":"/a","last_opened_at":1,"agent":"codex"},
                 {"project_path":"/b","last_opened_at":2}]"#,
        )
        .unwrap();
        assert_eq!(read_projects(dir.path()).unwrap().len(), 2);
        assert_eq!(
            read_project_agent(dir.path(), Path::new("/a")).unwrap(),
            Agent::Claude
        );
        // (c) Absent key, and no record at all, both read as Claude.
        assert_eq!(
            read_project_agent(dir.path(), Path::new("/b")).unwrap(),
            Agent::Claude
        );
        assert_eq!(
            read_project_agent(dir.path(), Path::new("/nope")).unwrap(),
            Agent::Claude
        );
    }

    #[test]
    fn agent_set_writes_only_a_non_claude_agent() {
        // (d) Claude is the absent key: switching back restores the pre-M19 row byte for byte.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a", 1)]).unwrap();
        let pristine = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        set_project_agent(dir.path(), Path::new("/a"), agy()).unwrap();
        assert_eq!(
            read_project_agent(dir.path(), Path::new("/a")).unwrap(),
            agy()
        );
        let raw =
            String::from_utf8(std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap()).unwrap();
        assert!(
            raw.contains(&format!("\"agent\": \"{}\"", crate::agent::AGENT_AGY)),
            "{raw}"
        );
        set_project_agent(dir.path(), Path::new("/a"), Agent::Claude).unwrap();
        assert_eq!(
            std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap(),
            pristine
        );
        assert!(set_project_agent(dir.path(), Path::new("/nope"), agy()).is_err());
    }

    #[test]
    fn agent_set_refuses_a_remote_row_leaving_the_file_untouched() {
        // (e) The `remote` invariant, enforced in the setter before the write.
        let dir = TempDir::new().unwrap();
        let remote = add_remote(dir.path(), mini("/r"), 1).unwrap();
        let before = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        assert!(matches!(
            set_project_agent(dir.path(), &remote.path, agy()),
            Err(ConfigError::Invalid(_))
        ));
        assert_eq!(
            std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap(),
            before,
            "a refused set must not write"
        );
        // Positive control: Claude is still settable there (it has every cap).
        set_project_agent(dir.path(), &remote.path, Agent::Claude).unwrap();
    }

    #[test]
    fn agent_set_on_a_profile_row_resets_the_profile_in_the_same_write() {
        // (e2) M19 WP4 (operator): the agent is the root choice. An agent without the
        // `profiles` cap is NOT refused on a profile row; the row goes to the default profile.
        let dir = TempDir::new().unwrap();
        let mut profiled = p("/l", 2);
        profiled.profile = Some("neo".into());
        write_projects(dir.path(), &[profiled]).unwrap();
        set_project_agent(dir.path(), Path::new("/l"), agy()).unwrap();
        let row = &read_projects(dir.path()).unwrap()[0];
        assert_eq!(row.agent(), agy());
        assert_eq!(row.profile, None, "the profile is reset with the switch");
        // Switching back to Claude leaves the default profile (nothing restores "neo").
        set_project_agent(dir.path(), Path::new("/l"), Agent::Claude).unwrap();
        assert_eq!(read_projects(dir.path()).unwrap()[0].profile, None);
        // Positive control: a Claude switch on a profile row KEEPS the profile.
        let mut again = p("/m", 3);
        again.profile = Some("neo".into());
        write_projects(dir.path(), &[again]).unwrap();
        set_project_agent(dir.path(), Path::new("/m"), Agent::Claude).unwrap();
        assert_eq!(
            read_projects(dir.path()).unwrap()[0].profile.as_deref(),
            Some("neo")
        );
    }

    #[test]
    fn agent_row_refuses_a_profile_but_allows_clearing() {
        // (f) The same invariant from the other setter.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a", 1)]).unwrap();
        set_project_agent(dir.path(), Path::new("/a"), agy()).unwrap();
        assert!(matches!(
            set_project_profile(dir.path(), Path::new("/a"), Some("neo".into())),
            Err(ConfigError::Invalid(_))
        ));
        set_project_profile(dir.path(), Path::new("/a"), None).unwrap();
        set_project_profile(dir.path(), Path::new("/a"), Some("default".into())).unwrap();
        assert_eq!(read_projects(dir.path()).unwrap()[0].profile, None);
        // Positive control: a Claude row takes the same profile.
        set_project_agent(dir.path(), Path::new("/a"), Agent::Claude).unwrap();
        set_project_profile(dir.path(), Path::new("/a"), Some("neo".into())).unwrap();
    }

    #[test]
    fn remote_invariants_reject_a_capless_agent_and_read_an_unknown_one_as_claude() {
        // (g) A hand-edited remote row carrying an agent without the `remote` cap fails
        // `check_remote_invariants` (so `add_remote` will not touch it). M19 WP4: an UNKNOWN
        // value reads as Claude Code, which has the `remote` cap, so it passes.
        let mut row = p("/whatever", 1);
        row.path = PathBuf::from(mini("/r").key());
        row.remote = Some(mini("/r"));
        assert!(check_remote_invariants(&row).is_ok(), "positive control");
        row.agent = Some(crate::agent::AGENT_AGY.into());
        assert!(matches!(
            check_remote_invariants(&row),
            Err(ConfigError::Invalid(_))
        ));
        row.agent = Some("codex".into());
        assert!(check_remote_invariants(&row).is_ok());
    }

    #[test]
    fn drive_mode_field_is_reserved_and_round_trips() {
        let dir = TempDir::new().unwrap();
        let with_mode = vec![Project {
            path: PathBuf::from("/m"),
            last_opened_at: 1,
            last_closed_at: None,
            display_name: Some("m".into()),
            default_model: None,
            default_drive_mode: Some(DriveMode::Autopilot),
            supervisor_enabled: supervisor_enabled_default(),
            profile: None,
            remote: None,
            agent: None,
        }];
        write_projects(dir.path(), &with_mode).unwrap();
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read[0].default_drive_mode, Some(DriveMode::Autopilot));
    }

    /// Pins `DriveMode`'s wire vocabulary to **the literal strings the external consumer
    /// reads**. M12 WP4b fixed the 2-of-4 mismatch this test was created (in WP4a) to
    /// tripwire; the expectations below are now the correct values, and this test's job
    /// changed from *"fail when WP4b renames"* to *"fail if anyone renames them back."*
    ///
    /// | variant | wire value | |
    /// |---|---|---|
    /// | `StepByStep`    | `stepping`     | ⚠️ not the kebab-case form |
    /// | `Orchestrated`  | `orchestrated` | |
    /// | `Autopilot`     | `autopilot`    | |
    /// | `FullAutopilot` | `fsd`          | ⚠️ not the kebab-case form |
    ///
    /// Authority: `transitions.md:165` (*"drive_mode: stepping | orchestrated | autopilot
    /// | fsd"*), `session-handoff/SKILL.md:75`'s writer template, and 29 real archive WIP
    /// files (28 `autopilot`, 1 `orchestrated`).
    ///
    /// ⚠️ **The expectations below are TRANSCRIBED from `transitions.md`, not derived from
    /// this enum.** That is the entire value of the test: two of the four values are not
    /// the kebab-case form of their variant name, so anything computed from the Rust side
    /// (including a `rename_all` attribute, which is what shipped the bug) can be
    /// self-consistently wrong. A wrong value is **not** a compile error — the consumer is
    /// an external Perl allowlist, and a rejected mode makes the feature emit nothing at
    /// all for that mode. Modes 1 and 4 were broken exactly this way.
    ///
    /// **Why this test exists at all** — `drive_mode_round_trips` above writes
    /// `DriveMode::Autopilot` and reads back `DriveMode::Autopilot`, never inspecting the
    /// JSON. It passes identically whether the on-disk value is `autopilot`,
    /// `full-autopilot`, or `banana`. **A round-trip through your own serializer proves
    /// symmetry, not correctness** — the same blind spot that hid this bug from WP4a's own
    /// fixture (which shared a third, differently-wrong vocabulary) and from an evidence
    /// script's substring match. Only asserting the literal string catches it.
    #[test]
    fn drive_mode_serializes_to_these_literal_strings() {
        // The external consumer reads STRINGS out of YAML frontmatter; assert strings.
        let observed: Vec<String> = [
            DriveMode::StepByStep,
            DriveMode::Orchestrated,
            DriveMode::Autopilot,
            DriveMode::FullAutopilot,
        ]
        .iter()
        .map(|m| {
            serde_json::to_string(m)
                .unwrap()
                .trim_matches('"')
                .to_string()
        })
        .collect();

        // Transcribed by hand from `transitions.md:165`. Do NOT regenerate these from the
        // enum — see this test's doc comment for why that defeats its purpose.
        assert_eq!(
            observed,
            vec!["stepping", "orchestrated", "autopilot", "fsd"],
            "DriveMode's serialized vocabulary no longer matches what the workflow skills \
             read (`transitions.md:165`: stepping | orchestrated | autopilot | fsd). Two of \
             these four are NOT the kebab-case form of the variant name, so a `rename_all` \
             attribute or a 'tidied' rename will silently break modes 1 and 4 — the hook's \
             allowlist rejects the unknown value and emits nothing for that mode."
        );

        // `DriveMode::wire` is the one conversion production uses; hold it to the same strings.
        let by_wire = [
            (DriveMode::StepByStep, "stepping"),
            (DriveMode::Orchestrated, "orchestrated"),
            (DriveMode::Autopilot, "autopilot"),
            (DriveMode::FullAutopilot, "fsd"),
        ];
        for (mode, want) in by_wire {
            assert_eq!(mode.wire().as_deref(), Some(want), "{mode:?}");
        }

        // Each variant pinned to its wire value INDIVIDUALLY.
        // ⚠️ Asserted BY VARIANT, not by index into `observed`. These were `observed[1]` /
        // `observed[2]` until code review: positional indices into an array built 30 lines
        // above mean an editor who reorders that array silently changes what these lines
        // pin — while the test keeps passing.
        // M12 WP4b extended this from 2 variants to all 4: the two renamed ones are now the
        // ones most worth pinning by variant, since their values are the non-obvious ones.
        let wire = |m: DriveMode| {
            serde_json::to_string(&m)
                .unwrap()
                .trim_matches('"')
                .to_string()
        };
        assert_eq!(wire(DriveMode::StepByStep), "stepping");
        assert_eq!(wire(DriveMode::Orchestrated), "orchestrated");
        assert_eq!(wire(DriveMode::Autopilot), "autopilot");
        assert_eq!(wire(DriveMode::FullAutopilot), "fsd");

        // Deserialization must accept the same vocabulary — the field is read back off
        // disk, so a one-way rename would round-trip fine in Rust and still be wrong.
        let parse = |s: &str| serde_json::from_str::<DriveMode>(&format!("\"{s}\"")).unwrap();
        assert_eq!(parse("stepping"), DriveMode::StepByStep);
        assert_eq!(parse("fsd"), DriveMode::FullAutopilot);

        // And the OLD values are now REJECTED at the type level.
        assert!(serde_json::from_str::<DriveMode>("\"full-autopilot\"").is_err());
        assert!(serde_json::from_str::<DriveMode>("\"step-by-step\"").is_err());
    }

    /// The drive-mode vocabulary lives in **two languages**, and until this test nothing
    /// tied them together (M12 WP4b Phase 3 verify-codify).
    ///
    /// Rust owns the values above via `#[serde(rename = ...)]`. The Perl hook
    /// (`resources/claudesk-hook.pl`) owns an **independent literal allowlist** —
    /// `qw(stepping orchestrated autopilot fsd)` — and matches it EXACTLY, so an
    /// unrecognized value emits nothing at all.
    ///
    /// ⚠️ **The failure mode is silent, and both existing suites stay green through it.**
    /// The sibling test above pins the Rust side; `hook_pl_output.rs` pins the Perl side by
    /// feeding it hard-coded literals. Rename a variant on either side and **neither notices**
    /// — Claudesk writes the new value into `CLAUDESK_DRIVE_MODE`, the hook does not recognise
    /// it, stdout is byte-empty, and the drive-mode signal simply stops arriving. No crash, no
    /// error, no failing test; the only symptom is `/session-restore` asking a question it
    /// should have skipped. That is precisely this WP's constraint 1, where two of four
    /// variants were already serializing to values nothing consumed.
    ///
    /// ⚠️ **Reads the allowlist out of the real script rather than restating it**, so this
    /// cannot drift into a third copy of the vocabulary — the thing it exists to prevent.
    /// A hand-transcribed expectation here would be one more place to forget.
    #[test]
    fn the_perl_hook_allowlist_matches_rusts_drive_mode_vocabulary() {
        let script = include_str!("../../resources/claudesk-hook.pl");

        // Pull the literals out of `my %KNOWN = map { $_ => 1 } qw(a b c d);`. Anchored on
        // `qw(` inside the KNOWN assignment specifically — not a loose scan for the words,
        // which the script's own comments would satisfy
        // (`[[raw-guard-identifier-satisfied-by-own-comments]]`).
        let known_line = script
            .lines()
            .find(|l| l.contains("%KNOWN") && l.contains("qw("))
            .expect(
                "claudesk-hook.pl must define the drive-mode allowlist as `my %KNOWN = ... qw(...)`. \
                 If that line was restructured, update THIS test rather than deleting it — it is \
                 the only thing tying the Perl vocabulary to Rust's.",
            );
        let inner = known_line
            .split_once("qw(")
            .and_then(|(_, rest)| rest.split_once(')'))
            .map(|(list, _)| list)
            .expect("the qw(...) list must be on one line");
        let perl_allowlist: Vec<&str> = inner.split_whitespace().collect();

        let rust_vocabulary: Vec<String> = [
            DriveMode::StepByStep,
            DriveMode::Orchestrated,
            DriveMode::Autopilot,
            DriveMode::FullAutopilot,
        ]
        .iter()
        .map(|m| {
            serde_json::to_string(m)
                .unwrap()
                .trim_matches('"')
                .to_string()
        })
        .collect();

        assert_eq!(
            perl_allowlist, rust_vocabulary,
            "the Perl hook's allowlist and Rust's DriveMode vocabulary have DRIFTED.\n  \
             Perl accepts: {perl_allowlist:?}\n  Rust emits:   {rust_vocabulary:?}\n\
             Claudesk writes Rust's value into CLAUDESK_DRIVE_MODE and the hook matches its \
             own list EXACTLY, so any value in one list but not the other makes the \
             drive-mode signal silently stop reaching CC — no crash, no error, and every \
             other test still green. Fix whichever side is wrong; `transitions.md:165` is \
             the authority for both."
        );
    }

    /// ⚠️ **THE UPGRADE PATH — the single most important property of this field.**
    ///
    /// Every `projects.json` on the operator's machine predates WP0, so none carries the key.
    /// If an absent key deserialized to `bool`'s natural `Default` (**`false`**), the whole
    /// rotation would silently stop being supervised on first launch after the upgrade, with no
    /// UI change to explain it — the supervisor would simply appear dead. That is why
    /// `supervisor_enabled_default()` exists instead of `#[serde(default)]`.
    #[test]
    fn an_absent_supervisor_enabled_key_reads_as_on() {
        let dir = TempDir::new().unwrap();
        // Byte-for-byte the shape a pre-WP0 build writes: no `supervisor_enabled` anywhere.
        std::fs::write(
            dir.path().join(PROJECTS_FILE),
            br#"[{"project_path":"/a","last_opened_at":1},
                {"project_path":"/b","last_opened_at":2,"default_drive_mode":"autopilot"}]"#,
        )
        .unwrap();

        let projects = read_projects(dir.path()).expect("a pre-WP0 file must still parse");
        assert_eq!(projects.len(), 2);
        for p in &projects {
            assert!(
                p.supervisor_enabled,
                "{} deserialized to supervisor_enabled=false; a pre-WP0 file must read as ON",
                p.path.display()
            );
        }
    }

    /// The explicit values round-trip — so `false` on disk is honored, not overwritten by the
    /// default. (Without this, a default that ignored the stored value would pass the test
    /// above while making the toggle unusable.)
    #[test]
    fn an_explicit_supervisor_enabled_value_is_honored_in_both_directions() {
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join(PROJECTS_FILE),
            br#"[{"project_path":"/off","last_opened_at":1,"supervisor_enabled":false},
                {"project_path":"/on","last_opened_at":2,"supervisor_enabled":true}]"#,
        )
        .unwrap();

        let projects = read_projects(dir.path()).unwrap();
        let off = projects
            .iter()
            .find(|p| p.path == Path::new("/off"))
            .unwrap();
        let on = projects
            .iter()
            .find(|p| p.path == Path::new("/on"))
            .unwrap();
        assert!(!off.supervisor_enabled, "an explicit false must be honored");
        assert!(on.supervisor_enabled);
    }

    /// The setter writes, and the value survives a read-back.
    #[test]
    fn set_supervisor_enabled_persists_and_round_trips() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/p"), 1).unwrap();
        // A NEWLY ADDED project starts supervised — the absent-key default, via the same fn.
        assert!(read_supervisor_enabled(dir.path(), Path::new("/p")));

        set_supervisor_enabled(dir.path(), Path::new("/p"), false).unwrap();
        assert!(!read_supervisor_enabled(dir.path(), Path::new("/p")));

        set_supervisor_enabled(dir.path(), Path::new("/p"), true).unwrap();
        assert!(read_supervisor_enabled(dir.path(), Path::new("/p")));
    }

    /// ⚠️ An UNKNOWN project reads as ON, never OFF. A project the store has never seen is not
    /// an opted-out project — treating it as OFF would silently disable supervision for any
    /// path the picker had not yet recorded.
    #[test]
    fn an_unknown_project_reads_as_supervised() {
        let dir = TempDir::new().unwrap();
        assert!(read_supervisor_enabled(
            dir.path(),
            Path::new("/never-seen")
        ));
    }

    /// Setting on a path with no record is an ERROR, not a silent insert — a typo'd path must
    /// not write a setting no UI will ever read back.
    #[test]
    fn set_supervisor_enabled_on_an_unknown_project_errors() {
        let dir = TempDir::new().unwrap();
        let err = set_supervisor_enabled(dir.path(), Path::new("/nope"), false).unwrap_err();
        assert!(matches!(err, ConfigError::Io(_)), "got {err:?}");
    }

    /// Documents the **blast radius of an unparseable `default_drive_mode`**, which is
    /// wider than it looks and was measured (not assumed) during the M12 WP4b rename.
    ///
    /// `read_projects` deserializes the whole file in one `from_slice`, so a single
    /// unknown mode string fails the **entire project list** with [`ConfigError::Parse`] —
    /// it is not scoped to the offending record, and the picker would present as empty
    /// rather than as "one project lost its mode".
    ///
    /// **Why the WP4b rename was nonetheless migration-free:** the field had never been
    /// written by any code path (its own doc comment said "never read or written", and
    /// both the real `com.claudesk.app` and `com.claudesk.app.dev` stores were checked at
    /// rename time — **0 occurrences of `default_drive_mode` in either**). So no on-disk
    /// value could exist in the old vocabulary. This test exists so that fact is recorded
    /// as a *measurement* rather than an assumption, and so the failure mode is pinned
    /// **before** the field has real users: the moment modes are actually being persisted,
    /// any future vocabulary change is a breaking migration and needs a lenient reader or
    /// a version bump, not another rename.
    #[test]
    fn an_unknown_drive_mode_string_fails_the_whole_project_list() {
        let dir = TempDir::new().unwrap();
        // The pre-WP4b wire value, i.e. exactly what a file written by an older build
        // would have carried had the field ever been written.
        std::fs::write(
            dir.path().join(PROJECTS_FILE),
            br#"[{"path":"/a","last_opened_at":1,"default_drive_mode":"full-autopilot"},
                {"path":"/b","last_opened_at":2}]"#,
        )
        .unwrap();

        let err = read_projects(dir.path()).unwrap_err();
        assert!(
            matches!(err, ConfigError::Parse(_)),
            "expected a Parse error, got {err:?}"
        );
        // ⚠️ Note what is NOT asserted: that project `/b` survives. It does not — the
        // whole read fails. That is the blast radius this test documents.
    }

    /// Pins the P1.4 doc corrections so they cannot silently regress.
    ///
    /// M12 WP4b removed two stale claims about [`Project::default_drive_mode`] — *"Never read
    /// or written"* and a *"Reserved for Phase 2 (WP15 …)"* reference to a numbering that no
    /// longer exists — plus a third found during the same pass: `default_model`'s own comment
    /// described the drive-mode field as a never-read placeholder, which this WP made false.
    ///
    /// **Why a test rather than trusting the edit:** these were verified once by a one-off
    /// `grep` at verify-auto, and nothing pinned the result. A doc claim that reverts is
    /// invisible to every other gate in this repo — `tsc`, clippy, and 810 passing tests are
    /// all indifferent to a comment — yet this particular class of claim is load-bearing: a
    /// future reader who trusts *"never read or written"* will mis-plan, which is precisely
    /// how WP4b's own task 4b.1 came to be written on a false premise.
    ///
    /// ⚠️ **This asserts an ABSENCE, and that direction is deliberate.** This repo has a
    /// logged failure mode where a source-text guard asserting a bare *identifier* is
    /// satisfied by the module's **own comments**, so it passes exactly when the code it
    /// names has been deleted (`[[raw-guard-identifier-satisfied-by-own-comments]]`). An
    /// absence assertion cannot be falsely satisfied that way: a comment mentioning the
    /// forbidden phrase makes this test FAIL, not pass.
    ///
    /// ⚠️ **The scope is the FIELD DOCS, not the whole file — and that narrowing was forced
    /// by this test failing on its first run.** Two test docs in this module (this one, and
    /// `an_unknown_drive_mode_string_fails_the_whole_project_list`) legitimately *quote* the
    /// retired phrasing to explain what changed; a whole-file scan cannot tell a historical
    /// quote from a live claim. So the haystack is the `Project` struct's field docs — the
    /// only place where the phrase would be an assertion about current behavior. ⚠️ Note the
    /// verify-auto `grep -c "Never read or written\|WP15"` returned **0** on this same file
    /// while a **lowercase** instance sat at line 628: the grep was case-sensitive and the
    /// quote is lowercase. Two independent runs of that grep agreed, and both were blind the
    /// same way — which is the argument for pinning this in a test with an explicit haystack
    /// rather than re-running a one-off grep.
    ///
    /// Per `CLAUDE.md`, a source-text guard verifies STRUCTURE, never RUNTIME. Used narrowly
    /// and honestly here: it is a tripwire against a stale claim returning, not a proof that
    /// the surviving prose is accurate.
    #[test]
    fn the_retired_drive_mode_doc_claims_do_not_come_back() {
        let src = include_str!("mod.rs");

        // Haystack = the `Project` struct definition only, where a claim about the field's
        // readership would be a live assertion rather than a historical quote in a test doc.
        let start = src
            .find("pub struct Project {")
            .expect("the Project struct declaration moved; re-scope this guard");
        let end = src[start..]
            .find("\n}")
            .map(|rel| start + rel)
            .expect("could not find the end of the Project struct");
        let field_docs = &src[start..end];

        for stale in [
            // The two claims P1.4 removed from `default_drive_mode`'s own doc comment.
            // Matched case-insensitively — see the doc comment above for why.
            "never read or written",
            "reserved for phase 2",
            // The pre-M12 WP numbering the second claim referenced.
            "wp15",
        ] {
            assert!(
                !field_docs.to_lowercase().contains(stale),
                "the retired doc claim {stale:?} is back in `Project`'s field docs. \
                 `default_drive_mode` has been LIVE since M12 WP4b (written by \
                 set_default_drive_mode, read at spawn to compose CLAUDESK_DRIVE_MODE). \
                 If you are re-adding this text, the field's readership genuinely changed — \
                 update the field docs and this test together."
            );
        }

        // The inverse half: the corrected claim must actually be present IN THE FIELD DOCS.
        // Absence-only would pass on a file that deleted the documentation entirely — and,
        // now that the haystack is a slice, it would also pass on a mis-scoped empty slice.
        assert!(
            field_docs.contains("LIVE since M12 WP4b"),
            "default_drive_mode's field doc no longer states that the field is live; the \
             absence assertions above would then be vacuously satisfied."
        );
        // Meta-guard against the haystack silently becoming useless: the slice must actually
        // contain the field it is about. Cheap, and it is the failure mode a `find`-based
        // window has (a moved declaration yields a valid-but-wrong slice).
        assert!(
            field_docs.contains("pub default_drive_mode"),
            "the guard's haystack no longer contains the default_drive_mode field — \
             re-scope it; every assertion above is vacuous as written."
        );
    }

    // ── Paydown WP8 — the funnel must be the ONLY write path ─────────────────────────
    //
    // ⚠️ WHY A GUARD AND NOT JUST THE FUNNEL. The standing lesson in this repo is that
    // extracting a correct mechanism proves the MECHANISM, not that callers use it — hit
    // four times here, once shipped as a CRITICAL (`docs/lessons/verify-self-tiers.md` §4).
    // `update_projects`/`update_settings` can be perfectly correct while a thirteenth mutator
    // is added next month that calls `write_projects` directly and silently re-opens both the
    // lost update and the shared-tmp `ENOENT` race. That regression is invisible to every
    // other test, because each individual write still works.

    /// Strip Rust comments so a guard is not satisfied by the very prose that describes it.
    ///
    /// ⚠️ Load-bearing here: the funnel's own doc comments name `write_projects` and
    /// `write_settings` repeatedly (they must, to say "only this may call them"), so an
    /// unstripped haystack would match those mentions and the guard would pass **exactly when
    /// the funnel was deleted** (`[[raw-guard-identifier-satisfied-by-own-comments]]`).
    fn strip_rust_comments(src: &str) -> String {
        let mut out = String::with_capacity(src.len());
        let mut rest = src;
        loop {
            // Block comments first, then line comments; whichever comes first wins.
            let block = rest.find("/*");
            let line = rest.find("//");
            // Whichever delimiter appears first decides; `None` sorts last.
            let block_first = match (block, line) {
                (Some(b), Some(l)) => b < l,
                (Some(_), None) => true,
                _ => false,
            };
            if block_first {
                let b = block.expect("block_first implies Some");
                out.push_str(&rest[..b]);
                rest = match rest[b + 2..].find("*/") {
                    Some(e) => &rest[b + 2 + e + 2..],
                    None => return out,
                };
            } else if let Some(l) = line {
                out.push_str(&rest[..l]);
                rest = match rest[l..].find('\n') {
                    Some(e) => &rest[l + e..],
                    None => return out,
                };
            } else {
                out.push_str(rest);
                return out;
            }
        }
    }

    /// The set of `fn` bodies in a module that call `needle(`, excluding `#[cfg(test)]` code.
    fn callers_of(src: &str, needle: &str) -> Vec<String> {
        let code = strip_rust_comments(src);
        // Everything before `mod tests` — test code may legitimately call the primitives.
        let prod = match code.find("mod tests {") {
            Some(i) => &code[..i],
            None => &code[..],
        };
        let mut found = Vec::new();
        let mut current = String::from("<module scope>");
        for line in prod.lines() {
            let t = line.trim_start();
            if let Some(rest) = t
                .strip_prefix("pub(crate) fn ")
                .or_else(|| t.strip_prefix("pub fn ").or_else(|| t.strip_prefix("fn ")))
            {
                current = rest
                    .split(['(', '<'])
                    .next()
                    .unwrap_or("?")
                    .trim()
                    .to_string();
            }
            if t.contains(&format!("{needle}(")) && !t.starts_with('#') {
                found.push(current.clone());
            }
        }
        found
    }

    #[test]
    fn only_the_funnel_writes_the_project_list() {
        let callers = callers_of(include_str!("mod.rs"), "write_projects");
        // The funnel is the only legitimate caller. `write_projects` itself appears as its own
        // definition line, which `callers_of` attributes to `write_projects` — allow that.
        let unexpected: Vec<_> = callers
            .iter()
            .filter(|f| f.as_str() != "update_projects" && f.as_str() != "write_projects")
            .collect();
        assert!(
            unexpected.is_empty(),
            "these fns call write_projects directly instead of going through update_projects, \
             which re-opens the lost update AND the shared-tmp ENOENT race: {unexpected:?}"
        );
    }

    #[test]
    fn only_the_funnel_writes_the_settings_file() {
        let callers = callers_of(include_str!("settings.rs"), "write_settings");
        // In `settings.rs` the only permitted mention is `write_settings`'s own definition;
        // every mutator must route through `update_settings` (which lives in `mod.rs`).
        let unexpected: Vec<_> = callers
            .iter()
            .filter(|f| f.as_str() != "write_settings")
            .collect();
        assert!(
            unexpected.is_empty(),
            "these fns in settings.rs call write_settings directly instead of update_settings: \
             {unexpected:?}"
        );
    }

    #[test]
    fn the_funnel_guard_is_not_vacuous() {
        // ⚠️ The anti-vacuity arm. If `callers_of` silently found nothing — a renamed helper, an
        // over-eager comment strip, a changed `fn` prefix — both guards above would pass while
        // checking nothing. Prove the walker actually resolves a known caller.
        let found = callers_of(include_str!("mod.rs"), "read_projects");
        assert!(
            found.iter().any(|f| f == "update_projects"),
            "the walker cannot see update_projects calling read_projects; it is broken, so the \
             two guards above are not checking anything. Found: {found:?}"
        );
        // And the comment stripper must really remove prose that names the primitives.
        let stripped = strip_rust_comments("// write_projects(x)\nlet y = 1;");
        assert!(
            !stripped.contains("write_projects"),
            "strip_rust_comments left a commented mention in place"
        );
    }

    /// M12 WP4c Phase 2 — the two drive-mode accessors must stay free of
    /// `#[allow(dead_code)]` now that both their named consumers exist.
    ///
    /// ⚠️ **This guards a blind spot in the ledger's own close condition.** That condition is
    /// *"`clippy --all-targets -- -D warnings` passes with the attribute absent"* — but a
    /// **stale** attribute suppresses precisely the warning that would flag it, so clippy
    /// passes just as happily *with* it present. Nothing in the gate fails; the attribute just
    /// misinforms the next reader about whether the code is live.
    ///
    /// That is not hypothetical: `read_default_drive_mode` kept its attribute for a whole WP
    /// **after** `resolve_cc_spawn_env` (`cc_session/mod.rs`, production code on the CC spawn
    /// path) became its real caller at WP4b Phase 2. It read as "not called yet" while being
    /// load-bearing for the entire drive-mode signal, and was only caught at WP4c verify-self
    /// by counting attributes instead of trusting the module header's prose.
    /// (`SURFACE-2026-08-10-ALLOW-DEAD-CODE-OUTLIVING-ITS-CONSUMER-IS-INVISIBLE-TO-THE-GATE`)
    ///
    /// ⚠️ **Deliberately scoped to these two functions, NOT crate-wide.** A crate-wide
    /// "no `#[allow(dead_code)]`" assertion would be wrong: `reclassify/mod.rs` carries 9 of
    /// them, each **legitimately** attributed to a consumer that genuinely has not landed
    /// ("the WP6 palette consumer of `Kind::family` hasn't landed — test-only"). The defect
    /// being guarded is **staleness**, not presence, and only a named-item check can tell those
    /// apart. Extend this list when a *new* accessor here gains a live consumer.
    #[test]
    fn the_live_drive_mode_accessors_carry_no_dead_code_allowance() {
        let src = include_str!("mod.rs");

        for (func, consumer) in [
            (
                "pub fn read_default_drive_mode(",
                "resolve_cc_spawn_env in cc_session/mod.rs (the CC spawn path)",
            ),
            (
                "pub fn set_default_drive_mode(",
                "commands::project_set_default_drive_mode (the picker cell's write path)",
            ),
        ] {
            let at = src
                .find(func)
                .unwrap_or_else(|| panic!("{func} moved or was renamed; re-scope this guard"));

            // Look back over the item's attributes + doc comment. 1200 bytes covers a long
            // doc block without reaching the previous item's attributes.
            let window_start = at.saturating_sub(1200);
            let preamble = &src[window_start..at];

            // Only an ATTRIBUTE counts — the doc comments above these fns discuss
            // `#[allow(dead_code)]` at length (explaining why it was removed), so a bare
            // substring search would be satisfied by the very prose describing its absence
            // (`[[raw-guard-identifier-satisfied-by-own-comments]]`). Strip doc/line comments
            // first, then look for the attribute on its own line.
            let code_only: String = preamble
                .lines()
                .filter(|l| {
                    let t = l.trim_start();
                    !t.starts_with("///") && !t.starts_with("//!") && !t.starts_with("//")
                })
                .collect::<Vec<_>>()
                .join("\n");

            assert!(
                !code_only.contains("#[allow(dead_code)]"),
                "{func} carries #[allow(dead_code)], but its named consumer EXISTS: {consumer}. \
                 A stale allowance is invisible to `clippy -D warnings` (it suppresses the very \
                 warning that would flag it), so nothing fails — it only misleads the next \
                 reader into thinking this code is unused. Remove the attribute; if clippy then \
                 reports it as genuinely dead, the consumer regressed and THAT is the bug."
            );
        }

        // Meta-guard: prove the comment-stripping above cannot make this vacuous. A synthetic
        // preamble containing the attribute as real code must be detected — otherwise a filter
        // bug would silently pass every case.
        let synthetic = "/// #[allow(dead_code)] in a doc comment\n#[allow(dead_code)]\n";
        let stripped: String = synthetic
            .lines()
            .filter(|l| {
                let t = l.trim_start();
                !t.starts_with("///") && !t.starts_with("//!") && !t.starts_with("//")
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            stripped.contains("#[allow(dead_code)]"),
            "the comment filter dropped a REAL attribute line; this guard would be vacuous"
        );
        assert!(
            !stripped.contains("in a doc comment"),
            "the comment filter failed to strip a doc line; this guard would false-positive"
        );
    }

    #[test]
    fn empty_list_round_trips() {
        // Removing the last project leaves an explicitly-empty list on disk —
        // distinct from the missing-file path. Writing [] then reading must
        // yield [], not an error and not the missing-file fallback masking a
        // real empty file.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[]).unwrap();
        assert!(dir.path().join(PROJECTS_FILE).exists());
        let read = read_projects(dir.path()).unwrap();
        assert!(read.is_empty());
    }

    // ── M20 WP1 — `add_or_touch_with(.., initial)`: the new-project sheet's one atomic insert ──

    fn raw_projects(dir: &Path) -> Vec<u8> {
        std::fs::read(dir.join(PROJECTS_FILE)).unwrap()
    }

    #[test]
    fn initial_on_insert_stores_each_value_normalized() {
        let dir = TempDir::new().unwrap();
        let initial = InitialSettings {
            agent: Some("claude".into()),
            profile: Some("  work  ".into()),
            model: Some("  opus ".into()),
            drive_mode: Some(DriveMode::Autopilot),
        };
        let rec =
            add_or_touch_with(dir.path(), PathBuf::from("/n/one"), 10, Some(&initial)).unwrap();
        // Claude is the ABSENT key; profile and model are trimmed; the mode is stored as-is.
        assert_eq!(rec.agent, None);
        assert_eq!(rec.profile.as_deref(), Some("work"));
        assert_eq!(rec.default_model.as_deref(), Some("opus"));
        assert_eq!(rec.default_drive_mode, Some(DriveMode::Autopilot));
        // The persisted row says the same (the return value is not the only contract).
        let stored = read_projects(dir.path()).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(stored[0], rec);
        let text = String::from_utf8(raw_projects(dir.path())).unwrap();
        assert!(text.contains("\"autopilot\""), "{text}");
        assert!(
            !text.contains("\"agent\""),
            "Claude must be an absent key: {text}"
        );
    }

    #[test]
    fn initial_blank_and_default_values_normalize_to_absent() {
        let dir = TempDir::new().unwrap();
        let initial = InitialSettings {
            agent: None,
            profile: Some(" default ".into()),
            model: Some("   ".into()),
            drive_mode: None,
        };
        let rec =
            add_or_touch_with(dir.path(), PathBuf::from("/n/two"), 10, Some(&initial)).unwrap();
        assert_eq!(rec.profile, None);
        assert_eq!(rec.default_model, None);
        assert_eq!(rec.default_drive_mode, None);
        assert_eq!(rec.agent, None);
    }

    #[test]
    fn initial_agy_is_stored_by_its_wire_name() {
        let dir = TempDir::new().unwrap();
        let initial = InitialSettings {
            agent: Some("agy".into()),
            ..Default::default()
        };
        let rec =
            add_or_touch_with(dir.path(), PathBuf::from("/n/agy"), 10, Some(&initial)).unwrap();
        assert_eq!(rec.agent.as_deref(), Some("agy"));
    }

    #[test]
    fn initial_on_an_already_listed_path_only_touches_the_row() {
        // The stale-`recents` case: the frontend thought the folder was new; it is not.
        let dir = TempDir::new().unwrap();
        let first = add_or_touch(dir.path(), PathBuf::from("/n/listed"), 10).unwrap();
        let initial = InitialSettings {
            agent: Some("agy".into()),
            profile: None,
            model: Some("opus".into()),
            drive_mode: Some(DriveMode::FullAutopilot),
        };
        let again =
            add_or_touch_with(dir.path(), PathBuf::from("/n/listed"), 20, Some(&initial)).unwrap();
        let expected = Project {
            last_opened_at: 20,
            ..first
        };
        assert_eq!(again, expected);
        assert_eq!(read_projects(dir.path()).unwrap(), vec![expected]);
    }

    #[test]
    fn initial_that_breaks_an_agent_invariant_is_refused_and_writes_nothing() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/n/existing"), 10).unwrap();
        let before = raw_projects(dir.path());
        let initial = InitialSettings {
            agent: Some("agy".into()),
            profile: Some("work".into()),
            ..Default::default()
        };
        let err = add_or_touch_with(dir.path(), PathBuf::from("/n/bad"), 20, Some(&initial));
        assert!(matches!(err, Err(ConfigError::Invalid(_))), "{err:?}");
        assert_eq!(raw_projects(dir.path()), before);
    }

    #[test]
    fn initial_with_an_unknown_agent_is_refused_and_writes_nothing() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/n/existing"), 10).unwrap();
        let before = raw_projects(dir.path());
        let initial = InitialSettings {
            agent: Some("gpt".into()),
            ..Default::default()
        };
        let err = add_or_touch_with(dir.path(), PathBuf::from("/n/bad"), 20, Some(&initial));
        assert!(matches!(err, Err(ConfigError::UnknownAgent(_))), "{err:?}");
        assert_eq!(raw_projects(dir.path()), before);
    }

    #[test]
    fn no_initial_writes_exactly_what_add_or_touch_writes() {
        let a = TempDir::new().unwrap();
        let b = TempDir::new().unwrap();
        add_or_touch(a.path(), PathBuf::from("/n/same"), 10).unwrap();
        add_or_touch_with(b.path(), PathBuf::from("/n/same"), 10, None).unwrap();
        assert_eq!(raw_projects(a.path()), raw_projects(b.path()));
        // And an all-`None` initial is the same row too: nothing to apply means nothing applied.
        let c = TempDir::new().unwrap();
        add_or_touch_with(
            c.path(),
            PathBuf::from("/n/same"),
            10,
            Some(&InitialSettings::default()),
        )
        .unwrap();
        assert_eq!(raw_projects(a.path()), raw_projects(c.path()));
    }

    #[test]
    fn initial_settings_wire_shape_is_camel_case() {
        let parsed: InitialSettings = serde_json::from_str(
            r#"{"agent":null,"profile":"work","model":"opus","driveMode":"stepping"}"#,
        )
        .unwrap();
        assert_eq!(parsed.drive_mode, Some(DriveMode::StepByStep));
        assert_eq!(parsed.profile.as_deref(), Some("work"));
        // Every field may be omitted.
        let empty: InitialSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, InitialSettings::default());
    }

    #[test]
    fn add_or_touch_returns_record_with_refreshed_timestamp() {
        // The returned record (not just the persisted list) is the API contract
        // a caller relies on to reflect new recency immediately. On a touch of an
        // existing path, the returned record carries the new timestamp and the
        // original display_name.
        let dir = TempDir::new().unwrap();
        let first = add_or_touch(dir.path(), PathBuf::from("/r/proj"), 100).unwrap();
        assert_eq!(first.last_opened_at, 100);
        assert_eq!(first.display_name.as_deref(), Some("proj"));

        let touched = add_or_touch(dir.path(), PathBuf::from("/r/proj"), 500).unwrap();
        assert_eq!(touched.last_opened_at, 500);
        // display_name is preserved across a touch, not re-derived/cleared.
        assert_eq!(touched.display_name.as_deref(), Some("proj"));
    }

    #[test]
    fn prune_missing_drops_gone_paths_keeps_present_and_returns_dropped() {
        let dir = TempDir::new().unwrap();
        // Two real subdirectories that exist on disk, one path that does not.
        let alive_a = dir.path().join("alive-a");
        let alive_b = dir.path().join("alive-b");
        std::fs::create_dir(&alive_a).unwrap();
        std::fs::create_dir(&alive_b).unwrap();
        let gone = dir.path().join("deleted-since");

        write_projects(
            dir.path(),
            &[
                p(alive_a.to_str().unwrap(), 100),
                p(gone.to_str().unwrap(), 200),
                p(alive_b.to_str().unwrap(), 300),
            ],
        )
        .unwrap();

        let dropped = prune_missing(dir.path()).unwrap();
        // The one missing path is returned as dropped...
        assert_eq!(dropped.len(), 1);
        assert_eq!(dropped[0].path, gone);
        // ...and the persisted list now holds only the two that exist.
        let remaining = read_projects(dir.path()).unwrap();
        assert_eq!(remaining.len(), 2);
        assert!(remaining.iter().all(|r| r.path != gone));
    }

    #[test]
    fn prune_missing_is_noop_when_all_present() {
        let dir = TempDir::new().unwrap();
        let alive = dir.path().join("alive");
        std::fs::create_dir(&alive).unwrap();
        write_projects(dir.path(), &[p(alive.to_str().unwrap(), 100)]).unwrap();

        // Capture the file's bytes; a no-drop prune must not rewrite the file.
        let before = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        let dropped = prune_missing(dir.path()).unwrap();
        assert!(dropped.is_empty());
        let after = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        assert_eq!(before, after, "no drops → no rewrite");
    }

    #[test]
    fn prune_missing_on_empty_store_is_empty_and_ok() {
        let dir = TempDir::new().unwrap();
        // No projects.json yet (first run) — prune returns nothing, no error.
        let dropped = prune_missing(dir.path()).unwrap();
        assert!(dropped.is_empty());
    }

    #[test]
    fn project_serializes_path_as_project_path_for_frontend_contract() {
        // The IPC payload field name is load-bearing: the frontend RecentProject
        // type reads `project_path`. A rename of this serde attribute would
        // silently break the picker. Pin it.
        let json = serde_json::to_string(&p("/x/repo", 1)).unwrap();
        assert!(
            json.contains("\"project_path\""),
            "path must serialize as project_path, got: {json}"
        );
        assert!(!json.contains("\"path\""));
    }

    // --- M11.5 WP1: per-project CC model override ---------------------------------
    //
    // The load-bearing property across this block is that UNSET is indistinguishable
    // on disk from pre-WP1: no key, no `null`. Every existing projects.json must
    // round-trip byte-identically for a user who never touches the control.

    #[test]
    fn unset_default_model_key_is_absent_from_serialized_json() {
        let json = serde_json::to_string(&p("/x/repo", 1)).unwrap();
        assert!(
            !json.contains("default_model"),
            "an unset override must not appear on disk at all (not even as null), got: {json}"
        );
    }

    #[test]
    fn legacy_file_without_default_model_key_parses_as_none() {
        // Forward-compat: a projects.json written by any pre-M11.5 build has no such
        // key. It must parse, not error, and read as "inherit CC's default".
        let dir = TempDir::new().unwrap();
        std::fs::write(
            dir.path().join(PROJECTS_FILE),
            r#"[{"project_path":"/a/one","last_opened_at":100,"display_name":"one"}]"#,
        )
        .unwrap();
        let projects = read_projects(dir.path()).unwrap();
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].default_model, None);
    }

    #[test]
    fn set_default_model_then_read_returns_the_value() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_model(dir.path(), Path::new("/a/one"), Some("opus".into())).unwrap();
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            Some("opus".to_string())
        );
    }

    #[test]
    fn set_default_model_accepts_a_model_that_does_not_exist_yet() {
        // Forward-compatibility, asked about directly by the operator at Phase 3
        // verify-human: *"what would happen if CC introduced a new model?"*
        //
        // The answer must be "it just works", and this is the layer where that is most
        // likely to be broken by a well-meaning addition — the store is the natural place
        // someone would slip in a "sanity check" against a known-models list. The sibling
        // test below uses `claude-fable-5`, which exists TODAY, so it would keep passing
        // against a validator seeded with today's models. This one cannot: the value is
        // deliberately not a real model and not in `MODEL_ALIAS_HINTS`.
        //
        // Any validation added here — an allowlist, a regex on the ID shape, a prefix
        // check — fails this test. That is the point.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_model(
            dir.path(),
            Path::new("/a/one"),
            Some("claude-nonexistent-model-from-the-future-9".into()),
        )
        .unwrap();
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            Some("claude-nonexistent-model-from-the-future-9".to_string()),
            "an unrecognized model must round-trip verbatim — CC adjudicates usability \
             (including entitlements, which no local list can know), not Claudesk"
        );
    }

    #[test]
    fn set_default_model_accepts_a_full_model_id_verbatim() {
        // The probe established an OPEN value set (alias OR full ID) and that CC — not
        // Claudesk — adjudicates usability. Nothing here may normalize or reject shapes.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_model(
            dir.path(),
            Path::new("/a/one"),
            Some("claude-fable-5".into()),
        )
        .unwrap();
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            Some("claude-fable-5".to_string())
        );
    }

    #[test]
    fn clearing_default_model_removes_the_key_rather_than_writing_null() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_model(dir.path(), Path::new("/a/one"), Some("opus".into())).unwrap();
        set_default_model(dir.path(), Path::new("/a/one"), None).unwrap();

        let raw = std::fs::read_to_string(dir.path().join(PROJECTS_FILE)).unwrap();
        assert!(
            !raw.contains("default_model"),
            "clearing must return the file to its unset shape, got: {raw}"
        );
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            None
        );
    }

    #[test]
    fn set_default_model_normalizes_blank_and_whitespace_to_unset() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();

        set_default_model(dir.path(), Path::new("/a/one"), Some("   ".into())).unwrap();
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            None,
            "whitespace-only must mean unset, never an argv token CC would reject"
        );

        set_default_model(dir.path(), Path::new("/a/one"), Some("  opus  ".into())).unwrap();
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            Some("opus".to_string()),
            "a padded value is trimmed, not stored with its padding"
        );
    }

    #[test]
    fn set_default_model_on_one_project_leaves_every_field_of_the_others_untouched() {
        // Named for exactly what it asserts (per the overstated-assertion class this
        // repo has hit three times): it compares the FULL sibling records, not one field.
        let dir = TempDir::new().unwrap();
        let mut other = p("/b/two", 200);
        other.default_model = Some("sonnet".into());
        other.default_drive_mode = Some(DriveMode::Autopilot);
        let untouched = p("/c/three", 300);
        write_projects(
            dir.path(),
            &[p("/a/one", 100), other.clone(), untouched.clone()],
        )
        .unwrap();

        set_default_model(dir.path(), Path::new("/a/one"), Some("opus".into())).unwrap();

        let after = read_projects(dir.path()).unwrap();
        let find = |path: &str| {
            after
                .iter()
                .find(|p| p.path == Path::new(path))
                .unwrap()
                .clone()
        };
        assert_eq!(
            find("/b/two"),
            other,
            "sibling record must be byte-identical"
        );
        assert_eq!(find("/c/three"), untouched);
        assert_eq!(after.len(), 3, "no project may be added or dropped");
        assert_eq!(find("/a/one").default_model, Some("opus".to_string()));
        assert_eq!(
            find("/a/one").display_name,
            Some("one".to_string()),
            "the target's own other fields must also survive"
        );
        assert_eq!(find("/a/one").last_opened_at, 100);
    }

    /// M12 WP1 Verdict (a) — the fact that disqualified storing the unclean-exit flag on
    /// [`Project`] (the verdict is recorded in `session_state`'s module doc).
    ///
    /// The property: [`write_projects`] serializes the WHOLE slice, so two interleaved
    /// read-modify-write callers **lose each other's edits** — last `rename` wins. (The
    /// sequential case is covered separately by
    /// `set_default_model_on_one_project_leaves_every_field_of_the_others_untouched`.)
    ///
    /// ⚠️ This test asserts the hazard EXISTS. It is not aspirational — if a future change
    /// serializes writers or adds per-record writes, this test SHOULD fail, and the correct
    /// response is to update `SURFACE-2026-08-03-PROJECTS-JSON-WRITERS-ARE-WHOLE-FILE-RMW`
    /// and Verdict (a)'s "Reopening condition", not to delete the test.
    #[test]
    fn interleaved_whole_file_writes_lose_the_earlier_writers_edit() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100), p("/b/two", 200)]).unwrap();

        // Writer A and writer B both snapshot the SAME pre-state — the interleaving a
        // single user action produces today.
        let mut snapshot_a = read_projects(dir.path()).unwrap();
        let mut snapshot_b = read_projects(dir.path()).unwrap();

        // Writer A stamps recency on /a/one (what `add_or_touch` does on open).
        snapshot_a
            .iter_mut()
            .find(|proj| proj.path == Path::new("/a/one"))
            .unwrap()
            .last_opened_at = 999;
        write_projects(dir.path(), &snapshot_a).unwrap();

        // Writer B sets a per-project field on the SAME record from its stale snapshot
        // (standing in for the unclean flag). `default_model` is used only because it is a
        // real per-project field — the hazard is about the write path, not the field.
        snapshot_b
            .iter_mut()
            .find(|proj| proj.path == Path::new("/a/one"))
            .unwrap()
            .default_model = Some("opus".into());
        write_projects(dir.path(), &snapshot_b).unwrap();

        let after = read_projects(dir.path()).unwrap();
        let target = after
            .iter()
            .find(|proj| proj.path == Path::new("/a/one"))
            .unwrap();

        // B's write landed...
        assert_eq!(
            target.default_model,
            Some("opus".to_string()),
            "last writer's own edit survives"
        );
        // ...and it DISCARDED A's, because B wrote a whole list built from a stale read.
        assert_eq!(
            target.last_opened_at, 100,
            "THE HAZARD: writer A's recency stamp was silently lost — this is why the \
             M12 unclean flag does NOT live on `Project` (Verdict (a)). If this assertion \
             starts failing, `projects.json` writes are no longer whole-file RMW and \
             Verdict (a)'s reopening condition has been met."
        );
    }

    #[test]
    fn read_default_model_for_an_unknown_path_is_none_not_an_error() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        // "No record" and "record with no override" are deliberately the same answer:
        // the spawn call site treats both as inherit-CC's-default.
        assert_eq!(
            read_default_model(dir.path(), Path::new("/nope")).unwrap(),
            None
        );
    }

    #[test]
    fn read_default_model_on_a_missing_store_is_none_not_an_error() {
        let dir = TempDir::new().unwrap();
        // First run: no projects.json at all. Must not error a spawn.
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            None
        );
    }

    #[test]
    fn set_default_model_on_an_unknown_path_is_an_error() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        // Unlike the reader, a write with nowhere to land must NOT report success —
        // that would present as a value that vanishes on the next read.
        let err = set_default_model(dir.path(), Path::new("/nope"), Some("opus".into()));
        assert!(err.is_err());
    }

    // ---- M12 WP4b: default_drive_mode accessors ----------------------------------
    // Mirrors of the default_model accessor tests above. The two fields deliberately
    // share a STORAGE posture (verbatim path compare, lenient read, strict write,
    // key-absent-when-unset) and deliberately do NOT share a CONSUMPTION posture —
    // model terminates in argv, mode terminates in an env var. See the field's docs.

    #[test]
    fn set_default_drive_mode_then_read_returns_the_value() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_drive_mode(dir.path(), Path::new("/a/one"), Some(DriveMode::Autopilot))
            .unwrap();
        assert_eq!(
            read_default_drive_mode(dir.path(), Path::new("/a/one")).unwrap(),
            Some(DriveMode::Autopilot)
        );
    }

    #[test]
    fn set_default_drive_mode_round_trips_all_four_modes_through_disk() {
        // Not a symmetry check — each mode is written, re-read from an actual file, AND
        // its on-disk STRING is asserted against the transcribed vocabulary. The
        // serializer test proves the mapping; this proves the mapping survives the store.
        for (mode, wire) in [
            (DriveMode::StepByStep, "stepping"),
            (DriveMode::Orchestrated, "orchestrated"),
            (DriveMode::Autopilot, "autopilot"),
            (DriveMode::FullAutopilot, "fsd"),
        ] {
            let dir = TempDir::new().unwrap();
            write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
            set_default_drive_mode(dir.path(), Path::new("/a/one"), Some(mode)).unwrap();

            assert_eq!(
                read_default_drive_mode(dir.path(), Path::new("/a/one")).unwrap(),
                Some(mode)
            );
            let raw = std::fs::read_to_string(dir.path().join(PROJECTS_FILE)).unwrap();
            assert!(
                raw.contains(&format!("\"default_drive_mode\": \"{wire}\"")),
                "expected {mode:?} to persist as {wire:?}; file was:\n{raw}"
            );
        }
    }

    #[test]
    fn clearing_the_drive_mode_removes_the_key_rather_than_writing_null() {
        // "Absent" is the inert state that keeps a plain-terminal `claude` byte-identical,
        // so a cleared mode must be indistinguishable from a never-set one on disk.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_drive_mode(dir.path(), Path::new("/a/one"), Some(DriveMode::Autopilot))
            .unwrap();
        set_default_drive_mode(dir.path(), Path::new("/a/one"), None).unwrap();

        let raw = std::fs::read_to_string(dir.path().join(PROJECTS_FILE)).unwrap();
        assert!(
            !raw.contains("default_drive_mode"),
            "cleared mode should leave no key at all; file was:\n{raw}"
        );
        assert!(
            !raw.contains("null"),
            "must not write null; file was:\n{raw}"
        );
        assert_eq!(
            read_default_drive_mode(dir.path(), Path::new("/a/one")).unwrap(),
            None
        );
    }

    /// M12 WP4c P2.2 — the drive mode must reach the FRONTEND, not merely disk.
    ///
    /// Every other drive-mode test above asserts the **disk** round-trip. None asserted
    /// what `list_projects` actually hands the webview, which is the property the picker
    /// cell's seed depends on: it reads `r.default_drive_mode` off the `recents` array
    /// rather than issuing a per-row IPC read.
    ///
    /// ⚠️ **Why the absence of a read command is the DESIGN, not an omission.** M11.5's
    /// repair (B) deleted a per-row `project_get_default_model` fetch because each call
    /// re-read + re-parsed + re-sorted the entire `projects.json` to obtain one field
    /// `list_projects` had **already** put on the wire — and because filtered-out rows
    /// unmount, clearing the filter box re-fired all N
    /// (`SURFACE-2026-07-31-QUALITY-WP1-PER-ROW-IPC-REFETCHES-DATA-ALREADY-ON-THE-WIRE`).
    /// This test is what makes the wire-seed path safe to rely on, so nobody "fixes" the
    /// missing getter by re-introducing that N+1.
    ///
    /// Asserts the serialized JSON directly rather than a Rust round-trip: a
    /// `#[serde(skip_serializing_if)]` typo or a stray `#[serde(skip)]` would keep the Rust
    /// struct field working while the value silently never left the process.
    #[test]
    fn the_drive_mode_is_serialized_onto_the_list_projects_wire() {
        let mut project = p("/a/one", 100);
        project.default_drive_mode = Some(DriveMode::FullAutopilot);

        // `list_projects` returns `Vec<Project>` verbatim, so serializing the vec IS the
        // wire payload the frontend receives.
        let wire = serde_json::to_string(&vec![project]).unwrap();
        assert!(
            wire.contains(r#""default_drive_mode":"fsd""#),
            "the drive mode must be present on the wire for the picker cell to seed from \
             `recents` (NOT via a per-row read command — see this test's docs); payload was:\n{wire}"
        );

        // …and an unset mode omits the key entirely rather than sending `null`, so the
        // frontend's `?? null` seed and a project predating the feature are one code path.
        let unset = serde_json::to_string(&vec![p("/a/two", 100)]).unwrap();
        assert!(
            !unset.contains("default_drive_mode"),
            "an unset mode must omit the key from the wire; payload was:\n{unset}"
        );
    }

    /// M19 WP2 verify-codify — `list_projects` returns `Vec<Project>` verbatim, so this IS the
    /// picker's payload. WP4's agent line seeds from it (never a per-row read, the drive-mode
    /// rule), and a Claude row must send no `agent` key at all.
    #[test]
    fn the_agent_is_serialized_onto_the_list_projects_wire() {
        let mut project = p("/a/one", 100);
        project.agent = Some(crate::agent::AGENT_AGY.into());
        let wire = serde_json::to_string(&vec![project]).unwrap();
        assert!(
            wire.contains(&format!(r#""agent":"{}""#, crate::agent::AGENT_AGY)),
            "{wire}"
        );
        let claude = serde_json::to_string(&vec![p("/a/two", 100)]).unwrap();
        assert!(!claude.contains("\"agent\""), "{claude}");
    }

    #[test]
    fn read_default_drive_mode_for_an_unknown_path_is_none_not_an_error() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        assert_eq!(
            read_default_drive_mode(dir.path(), Path::new("/nope")).unwrap(),
            None
        );
    }

    #[test]
    fn read_default_drive_mode_on_a_missing_store_is_none_not_an_error() {
        let dir = TempDir::new().unwrap();
        // First run: no projects.json. Must not error a spawn — an absent mode is inert.
        assert_eq!(
            read_default_drive_mode(dir.path(), Path::new("/a/one")).unwrap(),
            None
        );
    }

    #[test]
    fn set_default_drive_mode_on_an_unknown_path_is_an_error() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        let err =
            set_default_drive_mode(dir.path(), Path::new("/nope"), Some(DriveMode::Autopilot));
        assert!(err.is_err());
    }

    #[test]
    fn set_default_drive_mode_leaves_the_model_override_untouched_and_vice_versa() {
        // The two settings share one column in the picker cell (WP4a Verdict (f)) and one
        // whole-file writer. Setting either must not disturb the other.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_model(dir.path(), Path::new("/a/one"), Some("opus".into())).unwrap();
        set_default_drive_mode(dir.path(), Path::new("/a/one"), Some(DriveMode::StepByStep))
            .unwrap();

        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            Some("opus".to_string())
        );
        set_default_model(dir.path(), Path::new("/a/one"), None).unwrap();
        assert_eq!(
            read_default_drive_mode(dir.path(), Path::new("/a/one")).unwrap(),
            Some(DriveMode::StepByStep),
            "clearing the model must not clear the mode sharing its column"
        );
    }

    #[test]
    fn add_or_touch_preserves_an_existing_projects_drive_mode() {
        // The exact hazard the model field's sibling test guards, and the reason
        // SURFACE-2026-08-03-PROJECTS-JSON-WRITERS-ARE-WHOLE-FILE-RMW matters here:
        // add_or_touch runs on EVERY project open and rebuilds the record.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_drive_mode(
            dir.path(),
            Path::new("/a/one"),
            Some(DriveMode::FullAutopilot),
        )
        .unwrap();

        add_or_touch(dir.path(), PathBuf::from("/a/one"), 200).unwrap();

        assert_eq!(
            read_default_drive_mode(dir.path(), Path::new("/a/one")).unwrap(),
            Some(DriveMode::FullAutopilot),
            "a project open must not drop the drive mode"
        );
    }

    #[test]
    fn add_or_touch_preserves_an_existing_projects_default_model() {
        // add_or_touch runs on every project open. It refreshes last_opened_at and
        // clones the record — so a naive rebuild of the struct would silently drop
        // the override on the very next open.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        set_default_model(dir.path(), Path::new("/a/one"), Some("opus".into())).unwrap();

        let touched = add_or_touch(dir.path(), PathBuf::from("/a/one"), 999).unwrap();

        assert_eq!(touched.last_opened_at, 999, "touch still updates recency");
        assert_eq!(
            touched.default_model,
            Some("opus".to_string()),
            "the returned record must carry the override"
        );
        assert_eq!(
            read_default_model(dir.path(), Path::new("/a/one")).unwrap(),
            Some("opus".to_string()),
            "and it must still be on disk after the touch"
        );
    }

    #[test]
    fn add_or_touch_creates_a_new_project_with_no_override() {
        let dir = TempDir::new().unwrap();
        let created = add_or_touch(dir.path(), PathBuf::from("/fresh/repo"), 1).unwrap();
        assert_eq!(
            created.default_model, None,
            "a newly added project inherits CC's default"
        );
    }

    #[test]
    fn touch_closed_stamps_only_the_listed_known_projects() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a", 10), p("/b", 20), p("/c", 30)]).unwrap();
        touch_closed(
            dir.path(),
            &[
                PathBuf::from("/a"),
                PathBuf::from("/c"),
                PathBuf::from("/unknown"),
            ],
            99,
        )
        .unwrap();
        let read = read_projects(dir.path()).unwrap();
        let closed = |path: &str| {
            read.iter()
                .find(|r| r.path == Path::new(path))
                .unwrap()
                .last_closed_at
        };
        assert_eq!(closed("/a"), Some(99));
        assert_eq!(closed("/b"), None);
        assert_eq!(closed("/c"), Some(99));
        // Closing an unknown path must not ADD a project.
        assert_eq!(read.len(), 3);
        // The open stamp is untouched.
        assert_eq!(
            read.iter()
                .find(|r| r.path == Path::new("/a"))
                .unwrap()
                .last_opened_at,
            10
        );
    }

    #[test]
    fn touch_closed_matches_a_project_reached_through_a_symlink_on_either_side() {
        // The quit path passes the registry's CANONICAL keys (`open_project_paths`), the close
        // path the frontend's string-normalized path, and `projects.json` holds whatever the
        // dialog gave. Real directories, because `canonicalize` falls back to the input for a
        // path that does not exist, which is why the verbatim-compare test above cannot see this.
        let data = TempDir::new().unwrap();
        let tree = TempDir::new().unwrap();
        let real = tree.path().join("proj");
        let other = tree.path().join("other");
        std::fs::create_dir(&real).unwrap();
        std::fs::create_dir(&other).unwrap();
        let link = tree.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        // Never assume the TempDir path is canonical: on macOS it sits under /var -> /private/var.
        let real_canon = real.canonicalize().unwrap();
        let other_str = other.to_string_lossy().into_owned();
        let link_str = link.to_string_lossy().into_owned();
        let real_canon_str = real_canon.to_string_lossy().into_owned();
        let stamp_of = |path: &str| {
            read_projects(data.path())
                .unwrap()
                .into_iter()
                .find(|r| r.path == Path::new(path))
                .unwrap()
                .last_closed_at
        };

        // (a) Stored through the symlink; the quit path passes the realpath.
        write_projects(data.path(), &[p(&link_str, 1), p(&other_str, 2)]).unwrap();
        touch_closed(data.path(), std::slice::from_ref(&real_canon), 50).unwrap();
        assert_eq!(
            stamp_of(&link_str),
            Some(50),
            "stored via symlink, closed by realpath"
        );
        assert_eq!(
            stamp_of(&other_str),
            None,
            "an unlisted real dir stays unstamped"
        );

        // (b) Stored as the realpath; the close path passes the symlink with a trailing slash.
        write_projects(data.path(), &[p(&real_canon_str, 1), p(&other_str, 2)]).unwrap();
        touch_closed(data.path(), &[PathBuf::from(format!("{link_str}/"))], 60).unwrap();
        assert_eq!(
            stamp_of(&real_canon_str),
            Some(60),
            "stored as realpath, closed via symlink"
        );
        assert_eq!(stamp_of(&other_str), None);
        assert_eq!(
            read_projects(data.path()).unwrap().len(),
            2,
            "closing never adds a project"
        );
    }

    #[test]
    fn last_closed_at_is_absent_on_disk_until_stamped_and_round_trips() {
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a", 1)]).unwrap();
        let raw = std::fs::read_to_string(dir.path().join(PROJECTS_FILE)).unwrap();
        assert!(!raw.contains("last_closed_at"), "{raw}");
        touch_closed(dir.path(), &[PathBuf::from("/a")], 7).unwrap();
        let raw = std::fs::read_to_string(dir.path().join(PROJECTS_FILE)).unwrap();
        assert!(raw.contains("\"last_closed_at\": 7"), "{raw}");
    }

    // ── M17 WP2: remote rows ────────────────────────────────────────────────────────

    fn mini(path: &str) -> RemoteTarget {
        RemoteTarget {
            host: "user@mini-host".into(),
            path: path.into(),
        }
    }

    #[test]
    fn remote_key_is_the_ssh_url_form() {
        assert_eq!(remote_key("u@h", "/a/b"), "ssh://u@h/a/b");
        assert_eq!(mini("/x").key(), "ssh://user@mini-host/x");
        assert!(is_remote_key("ssh://u@h/a"));
        assert!(!is_remote_key("/Users/x/ssh://"));
    }

    #[test]
    fn split_remote_key_inverts_remote_key() {
        for (host, path) in [
            ("user@mini-host", "/Users/u/proj"),
            ("mini", "/"),
            ("user@[fe80::1%en0]", "/a/b c/d"),
        ] {
            assert_eq!(
                split_remote_key(&remote_key(host, path)),
                Some((host, path))
            );
        }
        for not_one in [
            "/Users/u/proj",
            "ssh://hostonly",
            "ssh:///no-host",
            "ssh:/x/y",
        ] {
            assert_eq!(split_remote_key(not_one), None, "{not_one}");
        }
    }

    #[test]
    fn a_remote_key_never_equals_an_absolute_local_path() {
        // Same path string on both sides: the remote key must differ from the local one, and
        // must not be readable as a local path at all.
        for path in ["/a", "/Users/me/proj", "/ssh:/h/p"] {
            let key = remote_key("h", path);
            assert_ne!(key, path);
            assert!(
                !key.starts_with('/'),
                "{key} would parse as an absolute local path"
            );
            assert!(!is_remote_key(path), "{path} must not read as a remote key");
        }
    }

    #[test]
    fn a_list_with_no_remote_key_round_trips_byte_identical() {
        // Existing projects.json files must be unaffected: `remote: None` is omitted on write.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[p("/a/one", 100)]).unwrap();
        let before = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        assert!(!String::from_utf8_lossy(&before).contains("remote"));
        let read = read_projects(dir.path()).unwrap();
        write_projects(dir.path(), &read).unwrap();
        let after = std::fs::read(dir.path().join(PROJECTS_FILE)).unwrap();
        assert_eq!(before, after);
    }

    #[test]
    fn a_remote_row_round_trips_and_is_keyed_by_its_remote_key() {
        let dir = TempDir::new().unwrap();
        let added = add_remote(dir.path(), mini("/Users/u/tank"), 5).unwrap();
        assert_eq!(
            added.path,
            PathBuf::from("ssh://user@mini-host/Users/u/tank")
        );
        assert_eq!(added.display_name.as_deref(), Some("tank"));
        assert!(added.is_remote());
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read, vec![added]);
    }

    #[test]
    fn adding_the_same_remote_twice_touches_rather_than_duplicates() {
        let dir = TempDir::new().unwrap();
        add_remote(dir.path(), mini("/r"), 5).unwrap();
        let again = add_remote(dir.path(), mini("/r"), 9).unwrap();
        assert_eq!(again.last_opened_at, 9);
        assert_eq!(read_projects(dir.path()).unwrap().len(), 1);
    }

    #[test]
    fn a_remote_row_and_a_local_row_at_the_same_path_string_coexist() {
        let dir = TempDir::new().unwrap();
        add_or_touch(dir.path(), PathBuf::from("/same"), 1).unwrap();
        add_remote(dir.path(), mini("/same"), 2).unwrap();
        let read = read_projects(dir.path()).unwrap();
        assert_eq!(read.len(), 2, "{read:?}");
        assert_eq!(read.iter().filter(|p| p.is_remote()).count(), 1);
    }

    #[test]
    fn add_remote_rejects_a_relative_path_and_an_empty_host() {
        let dir = TempDir::new().unwrap();
        assert!(matches!(
            add_remote(dir.path(), mini("rel/path"), 1),
            Err(ConfigError::Invalid(_))
        ));
        let no_host = RemoteTarget {
            host: String::new(),
            path: "/a".into(),
        };
        assert!(matches!(
            add_remote(dir.path(), no_host, 1),
            Err(ConfigError::Invalid(_))
        ));
        assert!(
            read_projects(dir.path()).unwrap().is_empty(),
            "nothing written"
        );
    }

    #[test]
    fn add_remote_refuses_an_unsafe_host_or_a_path_not_in_normal_form() {
        // The WP2 review's MAJOR: these were checked only by the preflight, so a caller that
        // skipped it (or a future one) could store them. Each case on its own.
        for (host, path) in [
            ("-oProxyCommand=touch /tmp/x", "/r"),
            ("a b", "/r"),
            ("me@mini", "/r/"),
            ("me@mini", "/a//b"),
            ("me@mini", "/a/./b"),
            ("me@mini", "/a/../b"),
        ] {
            let dir = TempDir::new().unwrap();
            let target = RemoteTarget {
                host: host.into(),
                path: path.into(),
            };
            assert!(
                matches!(
                    add_remote(dir.path(), target, 1),
                    Err(ConfigError::Invalid(_))
                ),
                "{host:?} {path:?} must be refused"
            );
            assert!(
                !dir.path().join(PROJECTS_FILE).exists(),
                "{host:?} {path:?}: nothing written"
            );
        }
    }

    #[test]
    fn the_remote_invariants_check_the_host_and_path_of_a_stored_row() {
        // A hand-edited row whose key matches its (bad) target: only the validation catches it.
        for (host, path) in [("-oProxyCommand=x", "/r"), ("me@mini", "/r/")] {
            let target = RemoteTarget {
                host: host.into(),
                path: path.into(),
            };
            let mut row = p("/whatever", 1);
            row.path = PathBuf::from(target.key());
            row.remote = Some(target);
            assert!(
                matches!(check_remote_invariants(&row), Err(ConfigError::Invalid(_))),
                "{host:?} {path:?}"
            );
        }
    }

    #[test]
    fn a_stored_row_with_a_bad_target_still_reads_so_the_list_survives() {
        // Degrade the row, never the list (the drive-mode blast-radius rule): a bad remote row is
        // listed (so it can be seen and removed) and refuses only at `validated()`.
        let dir = TempDir::new().unwrap();
        let bad = RemoteTarget {
            host: "-oProxyCommand=x".into(),
            path: "/r".into(),
        };
        let mut row = p("/whatever", 1);
        row.path = PathBuf::from(bad.key());
        row.remote = Some(bad);
        write_projects(dir.path(), &[row, p("/local", 2)]).unwrap();
        let read = read_projects(dir.path()).expect("the list must still read");
        assert_eq!(read.len(), 2);
        let remote = read.iter().find(|p| p.is_remote()).unwrap();
        assert!(remote.remote.as_ref().unwrap().validated().is_err());
    }

    #[test]
    fn the_remote_invariants_reject_a_key_mismatch_and_a_profile() {
        let mut row = p("/whatever", 1);
        row.remote = Some(mini("/r"));
        assert!(
            matches!(check_remote_invariants(&row), Err(ConfigError::Invalid(_))),
            "path != remote_key(remote) must be rejected"
        );
        row.path = PathBuf::from(mini("/r").key());
        assert!(check_remote_invariants(&row).is_ok(), "positive control");
        row.profile = Some("work".into());
        assert!(
            matches!(check_remote_invariants(&row), Err(ConfigError::Invalid(_))),
            "remote + a non-default profile must be rejected"
        );
        row.profile = Some(profiles::DEFAULT_PROFILE.into());
        assert!(
            check_remote_invariants(&row).is_ok(),
            "the default profile is no profile"
        );
    }

    #[test]
    fn add_remote_refuses_to_touch_a_malformed_stored_row() {
        // A hand-edited row carrying the key AND a profile: touching it would bless it.
        let dir = TempDir::new().unwrap();
        let mut bad = p("/r", 1);
        bad.path = PathBuf::from(mini("/r").key());
        bad.remote = Some(mini("/r"));
        bad.profile = Some("work".into());
        write_projects(dir.path(), &[bad]).unwrap();
        assert!(matches!(
            add_remote(dir.path(), mini("/r"), 2),
            Err(ConfigError::Invalid(_))
        ));
    }

    #[test]
    fn set_project_profile_refuses_a_remote_row_but_allows_clearing() {
        let dir = TempDir::new().unwrap();
        let row = add_remote(dir.path(), mini("/r"), 1).unwrap();
        assert!(matches!(
            set_project_profile(dir.path(), &row.path, Some("work".into())),
            Err(ConfigError::Invalid(_))
        ));
        set_project_profile(dir.path(), &row.path, None).unwrap();
        set_project_profile(dir.path(), &row.path, Some("default".into())).unwrap();
        assert_eq!(read_projects(dir.path()).unwrap()[0].profile, None);
    }

    #[test]
    fn add_or_touch_never_mints_a_remote_row_from_a_bare_key() {
        let dir = TempDir::new().unwrap();
        let key = PathBuf::from(mini("/r").key());
        assert!(matches!(
            add_or_touch(dir.path(), key.clone(), 1),
            Err(ConfigError::Invalid(_))
        ));
        assert!(read_projects(dir.path()).unwrap().is_empty());
        // ...but it DOES touch an existing remote row (this is `record_open`'s path).
        add_remote(dir.path(), mini("/r"), 1).unwrap();
        let touched = add_or_touch(dir.path(), key, 50).unwrap();
        assert_eq!(touched.last_opened_at, 50);
        assert!(touched.is_remote(), "the touch must keep the remote target");
    }

    /// ⚠️ THE data-loss guard (research Risk 1). Mutation-proven at WP2 Phase 1: deleting
    /// `p.is_remote() ||` from `prune_missing`'s partition makes this test fail.
    /// A remote row that fails [`RemoteTarget::validated`], as a hand-edited `projects.json`
    /// would hold it. Its key matches its (bad) target, so only the validation can tell.
    fn invalid_remote_row() -> Project {
        let bad = RemoteTarget {
            host: "-oProxyCommand=touch /tmp/x".into(),
            path: "/r".into(),
        };
        let mut row = p("/whatever", 1);
        row.path = PathBuf::from(bad.key());
        row.remote = Some(bad);
        row
    }

    #[test]
    fn an_invalid_remote_row_survives_the_picker_mount_prune_so_it_stays_visible() {
        // M17 WP3 P1.verify-human.1 (operator decision A): an invalid stored remote row is KEPT
        // in the list and refused at open, never hidden. The picker runs `prune_missing` on every
        // mount, so a prune that dropped it would hide it after one launch.
        let dir = TempDir::new().unwrap();
        write_projects(dir.path(), &[invalid_remote_row()]).unwrap();
        let dropped = prune_missing(dir.path()).unwrap();
        assert!(dropped.is_empty(), "{dropped:?}");
        let listed = read_projects(dir.path()).unwrap();
        assert_eq!(listed.len(), 1);
        assert!(listed[0].remote.as_ref().unwrap().validated().is_err());
    }

    #[test]
    fn an_invalid_remote_row_can_still_be_removed() {
        // Decision A's remedy is "remove it and add it again", so Remove must not run the
        // invariants that make the row invalid.
        let dir = TempDir::new().unwrap();
        let bad = invalid_remote_row();
        write_projects(dir.path(), &[bad.clone(), p("/local", 2)]).unwrap();
        remove(dir.path(), &bad.path).unwrap();
        let left = read_projects(dir.path()).unwrap();
        assert_eq!(left.len(), 1);
        assert!(!left[0].is_remote());
    }

    #[test]
    fn prune_missing_never_drops_a_remote_row() {
        let dir = TempDir::new().unwrap();
        let present = TempDir::new().unwrap();
        add_or_touch(dir.path(), present.path().to_path_buf(), 1).unwrap();
        add_or_touch(dir.path(), PathBuf::from("/definitely/not/here/xyz"), 2).unwrap();
        let remote = add_remote(dir.path(), mini("/definitely/not/here/xyz"), 3).unwrap();
        assert!(
            !remote.path.exists(),
            "premise: the remote key is not a local path"
        );

        let dropped = prune_missing(dir.path()).unwrap();
        // Positive control: the pruner still prunes a missing LOCAL row.
        assert_eq!(dropped.len(), 1, "{dropped:?}");
        assert_eq!(dropped[0].path, PathBuf::from("/definitely/not/here/xyz"));
        let kept = read_projects(dir.path()).unwrap();
        assert!(
            kept.contains(&remote),
            "the remote row was pruned: {kept:?}"
        );
        assert_eq!(kept.len(), 2);
    }
}
