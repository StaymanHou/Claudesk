//! M19 WP3 P2.1 — the **Claude spawn characterization** (`arch/agent-clis.md` §B: "a
//! characterization test pins the Claude argv byte-identical before and after the refactor").
//!
//! Written and blessed against the PRE-refactor code, before `build_cc_argv` became
//! agent-parameterized. Each line of `claude_spawn_golden.txt` is one input combination and what a
//! Claude spawn composes from it: the argv, the env pairs, the inherited-env removal list and the
//! effective drive mode.
//!
//! ⚠️ **This file and the `.txt` must NOT change across the agent refactor.** The only part
//! allowed to change is the adapter, `super::tests::observe_claude_spawn`, because it is the one
//! place that calls production functions by name; keeping it outside this file makes any change
//! to how Claude is observed show up in review as a diff to that one function.
//!
//! Re-blessing (`CLAUDESK_BLESS_CLAUDE_SPAWN=1 cargo test claude_spawn_golden`) rewrites the
//! `.txt`. Do it ONLY for an intended change to Claude's spawn, and say so in the commit.

use super::tests::{observe_claude_spawn, ClaudeSpawnCase, GateRead, HostAxis};
use super::{CcPermissionMode, ResumeArm};
use crate::config_store::DriveMode;

const GOLDEN: &str = include_str!("claude_spawn_golden.txt");

fn all_cases() -> Vec<ClaudeSpawnCase> {
    let modes = [
        CcPermissionMode::Default,
        CcPermissionMode::Plan,
        CcPermissionMode::AcceptEdits,
        CcPermissionMode::Auto,
        CcPermissionMode::DontAsk,
        CcPermissionMode::BypassPermissions,
    ];
    let models: [Option<&'static str>; 3] = [None, Some("opus"), Some("   ")];
    let resumes = [ResumeArm::Fresh, ResumeArm::Continue];
    let profiles = [false, true];
    let gates = [GateRead::On, GateRead::Off, GateRead::Unreadable];
    let drives: [Option<DriveMode>; 2] = [None, Some(DriveMode::Autopilot)];
    let hosts = [HostAxis::Local, HostAxis::RemoteUnknown];
    let mut out = Vec::new();
    for mode in modes {
        for model in models {
            for resume in resumes {
                for profile in profiles {
                    for gate in gates {
                        for drive in drives {
                            for host in hosts {
                                out.push(ClaudeSpawnCase {
                                    mode,
                                    model,
                                    resume,
                                    profile,
                                    gate,
                                    drive,
                                    host,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

fn render() -> String {
    let mut s = String::new();
    for case in all_cases() {
        s.push_str(&observe_claude_spawn(&case));
        s.push('\n');
    }
    s
}

#[test]
fn claude_spawn_is_byte_identical_to_the_golden() {
    let now = render();
    if std::env::var_os("CLAUDESK_BLESS_CLAUDE_SPAWN").is_some() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/cc_session/claude_spawn_golden.txt"
        );
        std::fs::write(path, &now).expect("bless the golden");
        return;
    }
    // Non-vacuity: every combination has a line, and the axes actually move the output.
    assert_eq!(now.lines().count(), 6 * 3 * 2 * 2 * 3 * 2 * 2);
    assert!(GOLDEN.contains("--continue") && GOLDEN.contains("CLAUDESK_DRIVE_MODE=autopilot"));
    assert!(GOLDEN.contains("CLAUDE_CONFIG_DIR=") && GOLDEN.contains("--model opus"));
    for (i, (want, got)) in GOLDEN.lines().zip(now.lines()).enumerate() {
        assert_eq!(got, want, "Claude spawn changed at golden line {}", i + 1);
    }
    assert_eq!(
        now.lines().count(),
        GOLDEN.lines().count(),
        "line count changed"
    );
}
