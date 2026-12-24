//! M12 WP3 — the Tauri command surface for the auto-resume announcement.
//!
//! One command: [`picker_announce_actions`]. Rationale for why this is a **sibling** command
//! rather than a widening of `list_projects`, and why the gate is checked server-side, lives
//! on the parent module (the canonical home) rather than being restated here.

use tauri::{AppHandle, Manager};

use crate::config_store::settings::read_workflow_features_enabled;

use super::AnnounceMap;

/// The predicted auto-resume action for every known project, as one map.
///
/// **One call for the whole list (at picker open, and again after a row's agent or profile
/// changes); zero per-row round-trips.** Absent key = no prediction.
///
/// ⚠️ **An OFF gate does NOT return `{}`** — it suppresses only the gated `/session-restore`
/// arm, while the ungated `--continue` arm still yields entries (it reads Claudesk's own store
/// and serves every Claude Code user). What the OFF gate does guarantee is **no project-dir
/// IO**. Corrected at the 2026-08-12 paydown sweep; the claim predated the 2026-08-05 move
/// from a whole-feature gate to a per-arm one.
/// (`SURFACE-2026-08-05-QUALITY-WP3-STALE-WHOLE-FEATURE-GATE-DOCS`.)
///
/// Infallible by design: a degraded read (unreadable `projects.json`, missing
/// `session-state.json`, a vanished project dir) yields *fewer* predictions rather than an
/// error. A failure here must not break the picker — the cost of announcing nothing is a
/// label that does not appear, whereas a rejected `invoke` would surface an error toast on
/// the app's most-glanced surface for a purely advisory feature.
///
/// ⚠️ The returned map is a **prediction for display**. The click path re-derives the
/// decision; see the parent module's header for why that is what makes staleness harmless.
#[tauri::command]
pub fn picker_announce_actions(app: AppHandle) -> AnnounceMap {
    let Ok(dir) = app.path().app_data_dir() else {
        // No app-data dir: nothing to read, so nothing to announce. Fails toward silence.
        return AnnounceMap::new();
    };
    // Gate read is server-side and FIRST — an OFF gate returns before any project-dir IO.
    let gate_enabled = read_workflow_features_enabled(&dir).unwrap_or(false);
    // One home, the source the spawn uses too, for both reads that need it: a conversation-id
    // agent's exact resume key, and (paydown-2026-11-08 WP5: an untrusted folder's restore row is
    // announced as manual) the default profile's trust record, read only if some row reached the
    // restore arm.
    let home = app.path().home_dir().ok();
    // M18 WP4 — a remote row's host substrate, from the links' per-host cache (the funnel's
    // third input; a host not probed in this app session reads Unknown → closed).
    let links = app.try_state::<crate::remote_link::commands::SharedLinks>();
    let host_substrate = |host: &str| {
        links
            .as_ref()
            .map(|l| l.substrate(host))
            .unwrap_or(crate::remote_substrate::HostSubstrate::Unknown)
    };
    super::apply_trust(
        super::announce_actions(&dir, home.as_deref(), gate_enabled, &host_substrate),
        || {
            let home = home?;
            let path = crate::folder_trust::claude_json_path(
                &home,
                &crate::config_store::profiles::ConfigTarget::Default,
            );
            std::fs::read_to_string(path).ok()
        },
    )
}
