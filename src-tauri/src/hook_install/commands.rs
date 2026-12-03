//! Runtime wiring for hook registration: resolve the real paths, deploy the hook
//! script to app-data, compose the registered command, and (un)install.
//!
//! The pure merge/file logic lives in [`super`]; this module adds only the
//! runtime-dependent pieces (the `AppHandle`-resolved app-data dir, the user's
//! `~/.claude/settings.json` location, the bundled-resource copy + chmod) and the
//! single IPC command surface ([`hook_uninstall`]). [`install_on_launch`] is
//! called from the Tauri `setup` hook (not an IPC command — it runs once at
//! startup); [`hook_uninstall`] is exposed for a future settings toggle / teardown.

use std::path::{Path, PathBuf};

use tauri::{AppHandle, Manager};

use super::{install, uninstall};

/// Hook-script basename for the production identity (`com.claudesk.app`).
pub(crate) const HOOK_SCRIPT_NAME_PROD: &str = "claudesk-hook.pl";
/// Hook-script basename for the dev identity (identifier ending in `.dev`).
/// A DISTINCT basename is what lets the installed prod app and `pnpm tauri:dev`
/// coexist: it isolates the deployed script AND is the per-identity registration
/// marker that keeps each build touching only its own `settings.json` group
/// (see [`super::group_is_claudesk`] — Phase 2). NOTE: prod's basename is a
/// SUBSTRING of dev's, so marker matching must be basename-EXACT, not
/// `.contains()` (the substring trap — Phase 2 P2.2).
pub(crate) const HOOK_SCRIPT_NAME_DEV: &str = "claudesk-hook-dev.pl";

/// Pure derivation of the hook-script basename from the running app's bundle
/// identifier — the single source of truth for dev/prod isolation (Option A,
/// 2026-06-24). A dev build runs under the `tauri.dev.json` overlay's
/// `com.claudesk.app.dev` identifier; everything else (data dir, socket, this
/// script, the registration marker) follows from the identifier. Unit-tested.
pub(crate) fn script_basename(identifier: &str) -> &'static str {
    if is_dev_identity(identifier) {
        HOOK_SCRIPT_NAME_DEV
    } else {
        HOOK_SCRIPT_NAME_PROD
    }
}

/// THE dev/prod decision for every per-identity name the hook registrations use (the CC script
/// basename, the remote one, and M19 WP6's agent entry name + script). Only a TRAILING `.dev`
/// (the `tauri.dev.json` overlay's `com.claudesk.app.dev`) is dev.
pub(crate) fn is_dev_identity(identifier: &str) -> bool {
    identifier.ends_with(".dev")
}

/// The hook-script basename on a REMOTE host (M17 WP4, TC-2), per identity like
/// [`script_basename`]. ⚠️ Deliberately NOT the local basename: `merge_claudesk_hooks` adopts any
/// group whose script basename matches EXACTLY, so a host that also runs its own Claudesk would
/// have its local group rewritten by our remote install (and the two would flip-flop on every
/// launch). A distinct basename keeps each install touching only its own groups.
pub(crate) fn remote_script_basename(identifier: &str) -> &'static str {
    if is_dev_identity(identifier) {
        "claudesk-remote-hook-dev.pl"
    } else {
        "claudesk-remote-hook.pl"
    }
}

/// The deployed hook-script basename for THIS running build, from its identifier.
fn hook_script_name(app: &AppHandle) -> &'static str {
    script_basename(&app.config().identifier)
}

/// Path to the user's `~/.claude/settings.json` (where CC reads hook registrations).
pub(crate) fn user_settings_path() -> Result<PathBuf, String> {
    let home = dirs_home()?;
    Ok(home.join(".claude").join("settings.json"))
}

/// Resolve `$HOME` without pulling in an extra crate (Tauri's `path()` resolves
/// app dirs, not the bare home). `std::env::var("HOME")` is correct on macOS.
fn dirs_home() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "could not resolve $HOME".to_string())
}

/// Single-quote a path for safe interpolation into the `/bin/sh -c` command
/// string CC runs. macOS app-data paths contain a space (`Application Support`),
/// so an unquoted path word-splits and the hook never runs (the env value's tail
/// is mis-parsed as a command — observed live 2026-06-22). Wrap in single quotes;
/// escape any embedded single quote via the POSIX `'\''` idiom. Single quotes
/// also neutralize every other shell metacharacter, so this is robust regardless
/// of what the resolved path contains.
fn sh_quote(path: &Path) -> String {
    format!("'{}'", path.display().to_string().replace('\'', "'\\''"))
}

/// The exact `command` string Claudesk registers (also the idempotency/uninstall
/// marker). Sets `CLAUDESK_HOOK_SOCK` inline so the hook knows where to write,
/// then invokes the deployed Perl script. Both paths are shell-quoted: they are
/// app-controlled but NOT space-free — `app_data_dir()` resolves under
/// `~/Library/Application Support/…` on macOS.
fn hook_command(script_path: &Path, socket_path: &Path) -> String {
    format!(
        "CLAUDESK_HOOK_SOCK={} /usr/bin/perl {}",
        sh_quote(socket_path),
        sh_quote(script_path)
    )
}

/// Resolve the app-data dir (creating it), the deployed script path, and the
/// socket path together — the trio the launch wiring needs. The socket path comes
/// from [`crate::hook_socket::commands::hook_socket_path`] — the SINGLE source of
/// truth shared with WP3's listener, so the path we put in `CLAUDESK_HOOK_SOCK`
/// (where the hook writes) and the path the listener binds (where we read) can
/// never drift apart.
fn resolve_paths(app: &AppHandle) -> Result<(PathBuf, PathBuf), String> {
    let data_dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("could not resolve app data dir: {e}"))?;
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("could not create app data dir {}: {e}", data_dir.display()))?;
    let script = data_dir.join(hook_script_name(app));
    let socket = crate::hook_socket::commands::hook_socket_path(app)?;
    Ok((script, socket))
}

/// Deploy the bundled hook script into app-data (overwriting an older copy so an
/// app update refreshes it) and mark it executable.
fn deploy_hook_script(app: &AppHandle, dest: &Path) -> Result<(), String> {
    deploy_file(&bundled_resource(app, "resources/claudesk-hook.pl")?, dest)
}

/// A bundled resource's path on disk (`tauri.conf.json` `bundle.resources`).
fn bundled_resource(app: &AppHandle, resource: &str) -> Result<PathBuf, String> {
    app.path()
        .resolve(resource, tauri::path::BaseDirectory::Resource)
        .map_err(|e| format!("could not resolve bundled {resource}: {e}"))
}

/// Copy `src` over `dest` (an app update refreshes an older copy) and mark it executable.
fn deploy_file(src: &Path, dest: &Path) -> Result<(), String> {
    std::fs::copy(src, dest)
        .map_err(|e| format!("could not deploy hook script to {}: {e}", dest.display()))?;
    set_executable(dest)?;
    Ok(())
}

/// `chmod +x` the deployed script. NOTE: the registered `command` runs `/usr/bin/perl
/// <script>` (see `hook_command`), so the +x bit isn't exercised for invocation today — it's
/// defensive future-proofing in case the command form ever invokes the script path directly.
#[cfg(unix)]
fn set_executable(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let mut perms = std::fs::metadata(path)
        .map_err(|e| format!("could not stat hook script: {e}"))?
        .permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(path, perms).map_err(|e| format!("could not chmod hook script: {e}"))
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// Register Claudesk's hook on launch: deploy the script, then merge the hook
/// command into `~/.claude/settings.json` for the three M3 events. Idempotent,
/// additive, reversible (see [`super`]). Returns a human-readable error (the
/// caller surfaces it — never swallow, per the WP6/WP7-M2 IPC-error lesson).
/// Called from the Tauri `setup` hook in `lib.rs`.
pub fn install_on_launch(app: &AppHandle) -> Result<(), String> {
    let (script, socket) = resolve_paths(app)?;
    deploy_hook_script(app, &script)?;
    let command = hook_command(&script, &socket);
    let settings = user_settings_path()?;
    // ⚠️ The `~/.claude` install is UNCHANGED (F-b C.16) and is still this function's result.
    let default = install(&settings, &command).map_err(|e| {
        format!(
            "couldn't register the Claudesk hook in {}: {e}",
            settings.display()
        )
    });
    // F-b C.12 — then every listed profile. Self-healing: a profile whose entry was hand-deleted
    // gets it back here. A failure on one profile is reported and does NOT stop the others, and
    // never masks the `~/.claude` result above.
    for failure in install_into_profiles(&listed_profiles(app), &command) {
        eprintln!("[claudesk] hook install: {failure}");
        let _ = tauri::Emitter::emit(app, "hook-install-error", failure);
    }
    default
}

/// The profile list for THIS identity, or empty on an unreadable list (logged — a bad
/// `profiles.json` must not block the `~/.claude` install that every session depends on).
fn listed_profiles(app: &AppHandle) -> Vec<crate::config_store::profiles::Profile> {
    let Ok(dir) = app.path().app_data_dir() else {
        return Vec::new();
    };
    crate::config_store::profiles::read_profiles(&dir).unwrap_or_else(|e| {
        eprintln!("[claudesk] hook install: profile list unreadable, skipping profiles: {e}");
        Vec::new()
    })
}

/// A profile's settings file — where CC, run with `CLAUDE_CONFIG_DIR=<dir>`, reads hooks.
pub(crate) fn profile_settings_path(config_dir: &Path) -> PathBuf {
    config_dir.join("settings.json")
}

/// Register `command` into each profile's `settings.json` via the same additive, marker-scoped
/// merge as `~/.claude` (F-b C.12/C.13). Returns one message per profile that FAILED. A profile
/// whose directory is gone is skipped with a message — ⚠️ never recreated: writing a
/// `settings.json` would mint a directory the operator deleted.
pub(crate) fn install_into_profiles(
    profiles: &[crate::config_store::profiles::Profile],
    command: &str,
) -> Vec<String> {
    profiles
        .iter()
        .filter_map(|p| {
            if !p.config_dir.is_dir() {
                return Some(format!(
                    "profile \"{}\": {} no longer exists; not registered",
                    p.name,
                    p.config_dir.display()
                ));
            }
            let settings = profile_settings_path(&p.config_dir);
            install(&settings, command).err().map(|e| {
                format!(
                    "profile \"{}\": couldn't register the Claudesk hook in {}: {e}",
                    p.name,
                    settings.display()
                )
            })
        })
        .collect()
}

/// This build's hook command (deploying the script first, as launch does). For the profile
/// adopt / remove paths, which need the exact marker this identity registers with.
pub(crate) fn this_builds_hook_command(app: &AppHandle) -> Result<String, String> {
    let (script, socket) = resolve_paths(app)?;
    deploy_hook_script(app, &script)?;
    Ok(hook_command(&script, &socket))
}

/// Register this build's hook into one profile dir (adopt / create).
pub(crate) fn register_profile(config_dir: &Path, command: &str) -> Result<(), String> {
    let settings = profile_settings_path(config_dir);
    install(&settings, command).map_err(|e| {
        format!(
            "couldn't register the Claudesk hook in {}: {e}",
            settings.display()
        )
    })
}

/// Remove ONLY this build's hook entries from one profile dir ("remove from Claudesk, keep the
/// dir" — F-b D.23). A foreign hook, or another identity's entry, is left untouched. A missing
/// directory is not an error: there is nothing left to unregister.
pub(crate) fn unregister_profile(config_dir: &Path, command: &str) -> Result<(), String> {
    if !config_dir.is_dir() {
        return Ok(());
    }
    let settings = profile_settings_path(config_dir);
    uninstall(&settings, command).map_err(|e| {
        format!(
            "couldn't unregister the Claudesk hook from {}: {e}",
            settings.display()
        )
    })
}

/// M19 WP6 — the agent CLIs whose status hook Claudesk registers at this launch: those with a
/// [`crate::agent::HookRegistration`] that availability says are usable. An agent that is not
/// installed (or is below its minimum version) gets NO file written (arch §C: "install only when
/// `agy` is on PATH").
fn agent_registrations(
    availability: &crate::agent::availability::AvailabilityMap,
) -> Vec<&'static crate::agent::HookRegistration> {
    crate::agent::Agent::ALL
        .into_iter()
        .filter(|agent| availability.get(agent.as_wire()) == Some(&true))
        .filter_map(|agent| agent.cli().hook_registration.as_ref())
        .collect()
}

/// Every agent registration, available or not: uninstall removes ours wherever it may be.
fn all_agent_registrations() -> Vec<&'static crate::agent::HookRegistration> {
    crate::agent::Agent::ALL
        .into_iter()
        .filter_map(|agent| agent.cli().hook_registration.as_ref())
        .collect()
}

/// M19 WP6 — deploy each available agent's script and register its named entry (arch §C).
/// Everything runtime-dependent is injected (`home`, the app-data dir, the socket, the identity,
/// and how a bundled resource resolves), so a test drives it against a `TempDir`. Returns one
/// message per agent that FAILED; one failure never stops another agent, and a failed deploy
/// registers nothing (no entry pointing at a script that is not there).
pub(crate) fn install_agent_hooks(
    availability: &crate::agent::availability::AvailabilityMap,
    home: &Path,
    data_dir: &Path,
    socket: &Path,
    dev: bool,
    resource: &dyn Fn(&str) -> Result<PathBuf, String>,
) -> Vec<String> {
    agent_registrations(availability)
        .into_iter()
        .filter_map(|reg| {
            let names = reg.names(dev);
            let script = data_dir.join(names.script);
            let file = home.join(reg.file_from_home);
            let outcome = resource(reg.script_resource)
                .and_then(|src| deploy_file(&src, &script))
                .and_then(|()| {
                    let entry =
                        super::named_entry::entry_value(reg, &hook_command(&script, socket));
                    super::named_entry::install(&file, names.entry, &entry).map_err(|e| {
                        format!(
                            "couldn't register the Claudesk hook \"{}\" in {}: {e}",
                            names.entry,
                            file.display()
                        )
                    })
                });
            outcome.err()
        })
        .collect()
}

/// M19 WP6 — remove THIS identity's named entry from every agent's hooks file. Only our name: a
/// user's entries, and the other identity's, stay byte-identical; an absent file stays absent.
pub(crate) fn uninstall_agent_hooks(home: &Path, dev: bool) -> Vec<String> {
    all_agent_registrations()
        .into_iter()
        .filter_map(|reg| {
            let name = reg.names(dev).entry;
            let file = home.join(reg.file_from_home);
            super::named_entry::uninstall(&file, name)
                .map_err(|e| {
                    format!(
                        "couldn't unregister the Claudesk hook \"{name}\" from {}: {e}",
                        file.display()
                    )
                })
                .err()
        })
        .collect()
}

/// M19 WP6 — the launch half: called on the agent-availability worker in `lib.rs` once the map is
/// resolved (the probe execs a process, so never on the main thread). Each failure is logged and
/// emitted as `hook-install-error`, never swallowed.
pub fn install_agent_hooks_on_launch(
    app: &AppHandle,
    availability: &crate::agent::availability::AvailabilityMap,
) {
    let failures = match (resolve_paths(app), dirs_home(), app.path().app_data_dir()) {
        (Ok((_, socket)), Ok(home), Ok(data_dir)) => install_agent_hooks(
            availability,
            &home,
            &data_dir,
            &socket,
            is_dev_identity(&app.config().identifier),
            &|resource| bundled_resource(app, resource),
        ),
        (paths, home, data_dir) => vec![format!(
            "agent hook install skipped: {}",
            [
                paths.err(),
                home.err(),
                data_dir.err().map(|e| e.to_string())
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("; ")
        )],
    };
    for failure in failures {
        eprintln!("[claudesk] hook install: {failure}");
        let _ = tauri::Emitter::emit(app, "hook-install-error", failure);
    }
}

/// Remove Claudesk's hook from `~/.claude/settings.json` (only ours). Exposed for
/// a future settings toggle / clean teardown. Requires resolving the same command
/// marker we installed with, so the removal targets exactly our entry.
#[tauri::command]
pub fn hook_uninstall(app: AppHandle) -> Result<(), String> {
    let (script, socket) = resolve_paths(&app)?;
    let command = hook_command(&script, &socket);
    let settings = user_settings_path()?;
    let claude = uninstall(&settings, &command).map_err(|e| {
        format!(
            "couldn't unregister the Claudesk hook in {}: {e}",
            settings.display()
        )
    });
    // M19 WP6 — and this identity's entry in every agent CLI's hooks file. Attempted even when
    // the `~/.claude` removal failed; every failure is reported.
    let agents = uninstall_agent_hooks(&dirs_home()?, is_dev_identity(&app.config().identifier));
    uninstall_outcome(claude, agents)
}

/// `hook_uninstall`'s result: `Ok` only when the `~/.claude` removal and every agent removal
/// succeeded; otherwise EVERY failure, `~/.claude`'s first, joined with `"; "` (one failure
/// never hides another).
fn uninstall_outcome(claude: Result<(), String>, agents: Vec<String>) -> Result<(), String> {
    let failures: Vec<String> = claude.err().into_iter().chain(agents).collect();
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── F-b Phase 3: per-profile registration ──────────────────────────────────────────────

    /// Comment-stripped, whitespace-flattened production source of a file, for CALLER pins.
    fn flat_production(src: &str) -> String {
        let production = src.split("#[cfg(test)]").next().unwrap_or(src);
        production
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join(" ")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join("")
            .replace(",)", ")")
    }

    /// The bodies are unit-tested above; this pins the four `AppHandle` CALLERS that no unit
    /// test can reach (the recurring defect shape: a correct mechanism nobody calls).
    #[test]
    fn profile_callers_route_through_the_tested_bodies() {
        let launch = flat_production(include_str!("commands.rs"));
        let at = launch
            .find("pubfninstall_on_launch(")
            .expect("install_on_launch moved; re-scope this guard");
        let body = &launch[at..];
        let body = &body[..body
            .find("fnlisted_profiles(")
            .expect("listed_profiles follows")];
        // The ~/.claude install is still made, and its result is what the function returns —
        // a profile failure can never change it (C.16).
        assert!(
            body.contains("letdefault=install(&settings,&command)"),
            "{body}"
        );
        assert!(
            body.contains("install_into_profiles(&listed_profiles(app),&command)"),
            "{body}"
        );
        assert!(body.trim_end().ends_with("default}"), "{body}");

        let cfg = flat_production(include_str!("../config_store/commands.rs"));
        assert!(
            cfg.contains("adopt_registered(&dir,Path::new(&config_dir),name.as_deref(),&command)")
        );
        assert!(cfg.contains("remove_unregistered(&dir,&name,&command)"));

        let tr = flat_production(include_str!("../transcript/commands.rs"));
        assert!(
            tr.contains("crate::config_store::commands::live_config_target(&app,&registry,")
                && tr.contains(".map(|target|transcript_root(&home,target))"),
            "transcript_tail no longer resolves the config root through the shared live target"
        );
        // paydown-2026-11-08 WP5: the folder-trust read is the other AppHandle caller of the
        // shared resolver, and it must map the target through `claude_json_path` (the default
        // profile's record is `~/.claude.json`, not under the transcript root).
        let ft = flat_production(include_str!("../folder_trust/commands.rs"));
        assert!(
            ft.contains("crate::config_store::commands::live_config_target(&app,&registry,")
                && ft.contains("claude_json_path(&home,&target)"),
            "folder_trusted no longer resolves the live profile's trust record"
        );
        // The picker's announce marks untrusted restore rows from the DEFAULT profile's record
        // (only default rows reach the restore arm, F-b ruling 4).
        let an = flat_production(include_str!("../announce/commands.rs"));
        assert!(
            an.contains(
                "super::apply_trust(super::announce_actions(&dir,gate_enabled,&host_substrate),"
            ) && an.contains(
                "claude_json_path(&home,&crate::config_store::profiles::ConfigTarget::Default)"
            ),
            "picker_announce_actions no longer applies the default profile's trust record"
        );
        assert!(
            !tr.contains("transcript_dir_for(&super::default_config_root(&home)"),
            "transcript_tail went back to assuming ~/.claude"
        );
    }

    const PROD: &str = "CLAUDESK_HOOK_SOCK='/d/hook.sock' /usr/bin/perl '/d/claudesk-hook.pl'";
    const DEV: &str = "CLAUDESK_HOOK_SOCK='/dd/hook.sock' /usr/bin/perl '/dd/claudesk-hook-dev.pl'";

    /// A `neo`-shaped settings.json: a deny fence, an allow-list, a statusline, and a FOREIGN
    /// hook that is not ours.
    fn neo_settings() -> serde_json::Value {
        serde_json::json!({
            "cleanupPeriodDays": 99999,
            "permissions": {
                "defaultMode": "auto",
                "allow": ["Bash(git status:*)"],
                "deny": ["Read(//Users/me/.local/state/neo/**)", "Bash(sqlite3:*)"]
            },
            "statusLine": { "type": "command", "command": "bash statusline.sh" },
            "hooks": {
                "Stop": [ { "matcher": "", "hooks": [ { "type": "command", "command": "notify.sh" } ] } ]
            }
        })
    }

    fn profile_at(dir: &Path, name: &str) -> crate::config_store::profiles::Profile {
        crate::config_store::profiles::Profile {
            name: name.to_string(),
            config_dir: dir.to_path_buf(),
            provenance: crate::config_store::profiles::Provenance::Adopted,
        }
    }

    fn read_json(p: &Path) -> serde_json::Value {
        serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
    }

    /// Everything except the `hooks` key, plus the foreign hook groups — i.e. what must survive.
    fn without_ours(mut v: serde_json::Value, ours: &str) -> serde_json::Value {
        if let Some(hooks) = v.get_mut("hooks").and_then(|h| h.as_object_mut()) {
            for groups in hooks.values_mut() {
                if let Some(arr) = groups.as_array_mut() {
                    arr.retain(|g| !g.to_string().contains(ours));
                }
            }
            hooks.retain(|_, g| g.as_array().is_some_and(|a| !a.is_empty()));
        }
        v
    }

    #[test]
    fn profile_registration_is_additive_and_preserves_every_foreign_key() {
        let d = tempfile::TempDir::new().unwrap();
        let settings = profile_settings_path(d.path());
        std::fs::write(
            &settings,
            serde_json::to_vec_pretty(&neo_settings()).unwrap(),
        )
        .unwrap();
        assert!(install_into_profiles(&[profile_at(d.path(), "neo")], PROD).is_empty());
        let after = read_json(&settings);
        // Ours is there, for every M3 event.
        let text = after.to_string();
        assert!(text.contains("claudesk-hook.pl"), "{text}");
        // Everything else is untouched: deny fence, allow-list, statusline, the foreign hook.
        assert_eq!(without_ours(after, "claudesk-hook.pl"), neo_settings());
    }

    #[test]
    fn profile_registration_is_idempotent_and_self_heals() {
        let d = tempfile::TempDir::new().unwrap();
        let settings = profile_settings_path(d.path());
        std::fs::write(
            &settings,
            serde_json::to_vec_pretty(&neo_settings()).unwrap(),
        )
        .unwrap();
        let profiles = [profile_at(d.path(), "neo")];
        install_into_profiles(&profiles, PROD);
        let once = std::fs::read(&settings).unwrap();
        install_into_profiles(&profiles, PROD);
        assert_eq!(
            std::fs::read(&settings).unwrap(),
            once,
            "second launch rewrote the file"
        );
        // Hand-delete our entry → the next launch restores it.
        std::fs::write(
            &settings,
            serde_json::to_vec_pretty(&neo_settings()).unwrap(),
        )
        .unwrap();
        install_into_profiles(&profiles, PROD);
        assert_eq!(std::fs::read(&settings).unwrap(), once);
    }

    #[test]
    fn profile_registration_skips_a_missing_dir_and_never_recreates_it() {
        let d = tempfile::TempDir::new().unwrap();
        let gone = d.path().join("claude-gone");
        let good = d.path().join("claude-ok");
        std::fs::create_dir(&good).unwrap();
        let failures =
            install_into_profiles(&[profile_at(&gone, "gone"), profile_at(&good, "ok")], PROD);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("\"gone\""), "{failures:?}");
        assert!(!gone.exists(), "a deleted profile dir was recreated");
        // The failure on one profile did not stop the next.
        assert!(profile_settings_path(&good).is_file());
    }

    #[test]
    fn profile_unregister_removes_only_this_builds_entry() {
        let d = tempfile::TempDir::new().unwrap();
        let settings = profile_settings_path(d.path());
        std::fs::write(
            &settings,
            serde_json::to_vec_pretty(&neo_settings()).unwrap(),
        )
        .unwrap();
        register_profile(d.path(), PROD).unwrap();
        register_profile(d.path(), DEV).unwrap();
        unregister_profile(d.path(), PROD).unwrap();
        let after = read_json(&settings);
        let text = after.to_string();
        assert!(
            !text.contains("'/d/claudesk-hook.pl'"),
            "prod entry survived: {text}"
        );
        assert!(
            text.contains("claudesk-hook-dev.pl"),
            "dev entry was removed: {text}"
        );
        assert_eq!(without_ours(after, "claudesk-hook-dev.pl"), neo_settings());
    }

    #[test]
    fn profile_unregister_of_a_missing_dir_is_ok_and_creates_nothing() {
        let d = tempfile::TempDir::new().unwrap();
        let gone = d.path().join("claude-gone");
        unregister_profile(&gone, PROD).unwrap();
        assert!(!gone.exists());
    }

    #[test]
    fn hook_command_embeds_socket_env_and_script_path() {
        let cmd = hook_command(
            Path::new("/app-data/claudesk-hook.pl"),
            Path::new("/app-data/hook.sock"),
        );
        assert_eq!(
            cmd,
            "CLAUDESK_HOOK_SOCK='/app-data/hook.sock' /usr/bin/perl '/app-data/claudesk-hook.pl'"
        );
    }

    #[test]
    fn hook_command_quotes_spaced_macos_app_data_path() {
        // Regression: the real macOS app-data path contains a space
        // (`Application Support`). An unquoted command word-splits under
        // `/bin/sh -c` and the hook never runs — observed live 2026-06-22
        // ("/bin/sh: Support/com.claudesk.app/hook.sock: No such file or
        // directory"). Both paths must be single-quoted so the space is inert.
        let cmd = hook_command(
            Path::new("/Users/me/Library/Application Support/com.claudesk.app/claudesk-hook.pl"),
            Path::new("/Users/me/Library/Application Support/com.claudesk.app/hook.sock"),
        );
        assert_eq!(
            cmd,
            "CLAUDESK_HOOK_SOCK='/Users/me/Library/Application Support/com.claudesk.app/hook.sock' \
             /usr/bin/perl '/Users/me/Library/Application Support/com.claudesk.app/claudesk-hook.pl'"
        );
        // The env value and script path are each a single shell word (quoted),
        // so no token outside the quotes can be mis-parsed as a command.
        assert!(cmd.contains("='/Users/me/Library/Application Support/"));
        assert!(cmd.contains("/usr/bin/perl '/Users/me/Library/Application Support/"));
    }

    #[test]
    fn sh_quote_escapes_embedded_single_quote() {
        // Defensive: a path with a literal single quote must still produce one
        // safe shell word via the POSIX '\'' idiom.
        let q = sh_quote(Path::new("/tmp/it's here/x.sock"));
        assert_eq!(q, "'/tmp/it'\\''s here/x.sock'");
    }

    #[test]
    fn script_basename_maps_prod_identifier_to_prod_script() {
        assert_eq!(script_basename("com.claudesk.app"), HOOK_SCRIPT_NAME_PROD);
        assert_eq!(script_basename("com.claudesk.app"), "claudesk-hook.pl");
    }

    #[test]
    fn script_basename_maps_dev_identifier_to_dev_script() {
        // The dev overlay (tauri.dev.json) sets this identifier; the distinct
        // basename is what isolates the deployed script + the settings.json marker.
        assert_eq!(
            script_basename("com.claudesk.app.dev"),
            HOOK_SCRIPT_NAME_DEV
        );
        assert_eq!(
            script_basename("com.claudesk.app.dev"),
            "claudesk-hook-dev.pl"
        );
    }

    #[test]
    /// M17 WP4 (TC-2): the remote basename is per identity and never equals EITHER local one,
    /// so the exact-basename merge can never adopt a local Claudesk's group on the same host.
    fn remote_script_basename_is_per_identity_and_never_a_local_one() {
        assert_eq!(
            remote_script_basename("com.claudesk.app"),
            "claudesk-remote-hook.pl"
        );
        assert_eq!(
            remote_script_basename("com.claudesk.app.dev"),
            "claudesk-remote-hook-dev.pl"
        );
        for id in ["com.claudesk.app", "com.claudesk.app.dev"] {
            for local in [HOOK_SCRIPT_NAME_PROD, HOOK_SCRIPT_NAME_DEV] {
                assert_ne!(remote_script_basename(id), local);
            }
        }
    }

    // ── M19 WP6: agent CLI hook registration ───────────────────────────────────────────────

    use crate::agent::availability::{resolve_all, AvailabilityMap};

    /// Every agent available (a probe that reports a high version).
    fn all_available() -> AvailabilityMap {
        resolve_all(&|_| Some("99.0.0".to_string()))
    }

    /// No probed agent available (a probe that finds nothing; Claude is assumed, and has no
    /// registration of this kind).
    fn none_available() -> AvailabilityMap {
        resolve_all(&|_| None)
    }

    /// The bundled resources, as the app resolves them: the crate's own `resources/` dir.
    fn real_resource(resource: &str) -> Result<PathBuf, String> {
        Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join(resource))
    }

    /// Sandbox: `<tmp>/h` as `$HOME`, `<tmp>/data` as the app-data dir. Short paths, kept apart.
    fn sandbox() -> (tempfile::TempDir, PathBuf, PathBuf, PathBuf) {
        let d = tempfile::TempDir::new().unwrap();
        let home = d.path().join("h");
        let data = d.path().join("data");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        let sock = data.join("hook.sock");
        (d, home, data, sock)
    }

    fn the_registration() -> &'static crate::agent::HookRegistration {
        let regs = all_agent_registrations();
        assert_eq!(
            regs.len(),
            1,
            "one agent CLI registers a named-entry hook today"
        );
        regs[0]
    }

    #[test]
    /// The ONE dev/prod decision: only a trailing `.dev` is dev, and every per-identity name
    /// (CC script, remote script, the agent entry + script) follows from it.
    fn is_dev_identity_is_the_one_rule_for_every_per_identity_name() {
        assert!(is_dev_identity("com.claudesk.app.dev"));
        for prod in [
            "com.claudesk.app",
            "com.claudesk.devtools",
            "com.dev.claudesk",
            "com.claudesk.app.dev2",
        ] {
            assert!(!is_dev_identity(prod), "{prod}");
        }
        let reg = the_registration();
        for (id, entry, script) in [
            ("com.claudesk.app", "claudesk", "claudesk-agy-hook.pl"),
            (
                "com.claudesk.app.dev",
                "claudesk-dev",
                "claudesk-agy-hook-dev.pl",
            ),
        ] {
            let names = reg.names(is_dev_identity(id));
            assert_eq!((names.entry, names.script), (entry, script), "{id}");
        }
        // The deployed script is a NEW basename, never the CC hook's, so the CC merge (exact
        // basename match) can never adopt it.
        for id in ["com.claudesk.app", "com.claudesk.app.dev"] {
            let script = reg.names(is_dev_identity(id)).script;
            assert_ne!(script, script_basename(id));
            assert_ne!(script, remote_script_basename(id));
        }
    }

    #[test]
    /// The launch gate: an agent that is not available gets NO file (not even `~/.gemini`), and
    /// no script is deployed.
    fn an_unavailable_agent_gets_no_file() {
        let (_d, home, data, sock) = sandbox();
        let failures =
            install_agent_hooks(&none_available(), &home, &data, &sock, true, &real_resource);
        assert!(failures.is_empty(), "{failures:?}");
        assert_eq!(
            std::fs::read_dir(&home).unwrap().count(),
            0,
            "home was written"
        );
        assert_eq!(
            std::fs::read_dir(&data).unwrap().count(),
            0,
            "a script was deployed"
        );
    }

    #[test]
    /// Available → the script is deployed under this identity's basename, and the hooks file
    /// holds exactly this identity's entry, whose commands point at THAT script and socket.
    /// A second launch leaves the file byte-identical.
    fn an_available_agent_gets_its_entry_and_its_script() {
        let (_d, home, data, sock) = sandbox();
        let reg = the_registration();
        let failures =
            install_agent_hooks(&all_available(), &home, &data, &sock, true, &real_resource);
        assert!(failures.is_empty(), "{failures:?}");
        let script = data.join(reg.dev.script);
        assert_eq!(
            std::fs::read(&script).unwrap(),
            std::fs::read(real_resource(reg.script_resource).unwrap()).unwrap()
        );
        assert_eq!(
            std::os::unix::fs::PermissionsExt::mode(
                &std::fs::metadata(&script).unwrap().permissions()
            ) & 0o777,
            0o755,
            "the deployed script is not executable"
        );
        let file = home.join(reg.file_from_home);
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let root = v.as_object().unwrap();
        assert_eq!(root.keys().collect::<Vec<_>>(), ["claudesk-dev"]);
        let want = super::super::named_entry::entry_value(reg, &hook_command(&script, &sock));
        assert_eq!(root["claudesk-dev"], want);
        assert!(
            want.to_string().contains(&format!(
                "CLAUDESK_HOOK_SOCK='{}' /usr/bin/perl '{}' Stop || true",
                sock.display(),
                script.display()
            )),
            "{want}"
        );
        let once = std::fs::read(&file).unwrap();
        install_agent_hooks(&all_available(), &home, &data, &sock, true, &real_resource);
        assert_eq!(std::fs::read(&file).unwrap(), once, "a relaunch rewrote it");
    }

    #[test]
    /// `hook_uninstall`'s outcome: Ok only when everything succeeded, else every failure
    /// (`~/.claude`'s first) — an agent failure is never hidden by a `~/.claude` one, or vice versa.
    fn uninstall_outcome_reports_every_failure() {
        assert_eq!(uninstall_outcome(Ok(()), vec![]), Ok(()));
        assert_eq!(
            uninstall_outcome(Err("claude".into()), vec![]),
            Err("claude".into())
        );
        assert_eq!(
            uninstall_outcome(Ok(()), vec!["a1".into(), "a2".into()]),
            Err("a1; a2".into())
        );
        assert_eq!(
            uninstall_outcome(Err("claude".into()), vec!["a1".into()]),
            Err("claude; a1".into())
        );
    }

    #[test]
    /// A deploy that fails registers NOTHING (no entry pointing at a missing script), and the
    /// failure is reported, never swallowed.
    fn a_failed_deploy_registers_nothing_and_is_reported() {
        let (_d, home, data, sock) = sandbox();
        let failures = install_agent_hooks(&all_available(), &home, &data, &sock, false, &|_| {
            Err("no such resource".to_string())
        });
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("no such resource"), "{failures:?}");
        assert!(!home.join(the_registration().file_from_home).exists());
        // The resource resolves, but the COPY fails (the bundled file is not there): the same.
        let failures = install_agent_hooks(&all_available(), &home, &data, &sock, false, &|_| {
            Ok(PathBuf::from("/nonexistent/claudesk-test/resource.pl"))
        });
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(
            failures[0].contains("could not deploy hook script"),
            "{failures:?}"
        );
        assert!(!home.join(the_registration().file_from_home).exists());
    }

    #[test]
    /// An unreadable hooks file is reported by name and left byte-identical.
    fn an_unreadable_hooks_file_is_reported_and_kept() {
        let (_d, home, data, sock) = sandbox();
        let file = home.join(the_registration().file_from_home);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, "{ broken").unwrap();
        let failures =
            install_agent_hooks(&all_available(), &home, &data, &sock, false, &real_resource);
        assert_eq!(failures.len(), 1, "{failures:?}");
        assert!(failures[0].contains("\"claudesk\""), "{failures:?}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "{ broken");
    }

    #[test]
    /// Uninstall removes this identity's entry only: the other identity's and a user's stay.
    /// An absent file creates nothing.
    fn uninstall_agent_hooks_removes_only_this_identitys_entry() {
        let (_d, home, data, sock) = sandbox();
        let reg = the_registration();
        assert!(uninstall_agent_hooks(&home, true).is_empty());
        assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0);

        let file = home.join(reg.file_from_home);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, r#"{"mine": {"Stop": [{"command": "x"}]}}"#).unwrap();
        install_agent_hooks(&all_available(), &home, &data, &sock, false, &real_resource);
        install_agent_hooks(&all_available(), &home, &data, &sock, true, &real_resource);
        assert!(uninstall_agent_hooks(&home, true).is_empty());
        let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let mut keys: Vec<_> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        assert_eq!(keys, ["claudesk", "mine"]);
    }

    #[test]
    /// The CALLERS no unit test reaches: the launch worker installs from the resolved map, and
    /// `hook_uninstall` also removes the agent entries.
    fn agent_hook_callers_route_through_the_tested_bodies() {
        // `lib.rs` has a `#[cfg(test)] mod test_support;` near the top, so cut at its test MODULE.
        let lib_src = include_str!("../lib.rs");
        let lib = flat_production(
            lib_src
                .split("#[cfg(test)]\nmod tests")
                .next()
                .unwrap_or(lib_src)
                .replace("#[cfg(test)]", "")
                .as_str(),
        );
        assert!(
            lib.contains("letresolved=availability.get_or_resolve();hook_install::commands::install_agent_hooks_on_launch(&worker_handle,resolved);"),
            "the availability worker no longer installs the agent hooks after resolving"
        );
        let cmd = flat_production(include_str!("commands.rs"));
        let at = cmd
            .find("pubfnhook_uninstall(")
            .expect("hook_uninstall moved; re-scope this guard");
        assert!(
            cmd[at..].contains(
                "uninstall_agent_hooks(&dirs_home()?,is_dev_identity(&app.config().identifier))"
            ),
            "hook_uninstall no longer removes the agent entries"
        );
        assert!(
            cmd[at..].contains("uninstall_outcome(claude,agents)}"),
            "hook_uninstall no longer returns the merged outcome of both removals"
        );
        let launch = &cmd[cmd
            .find("pubfninstall_agent_hooks_on_launch(")
            .expect("install_agent_hooks_on_launch moved")..];
        assert!(
            launch.contains("is_dev_identity(&app.config().identifier),&|resource|bundled_resource(app,resource))"),
            "{launch}"
        );
    }

    #[test]
    fn script_basename_only_dev_suffix_triggers_dev_script() {
        // Defensive: only a trailing `.dev` flips to the dev script. An identifier
        // that merely contains "dev" elsewhere stays prod.
        assert_eq!(
            script_basename("com.claudesk.devtools"),
            HOOK_SCRIPT_NAME_PROD
        );
        assert_eq!(script_basename("com.dev.claudesk"), HOOK_SCRIPT_NAME_PROD);
    }
}
