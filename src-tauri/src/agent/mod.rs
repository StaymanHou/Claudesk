//! M19 — the **agent axis**: which agent CLI a workspace runs in its left half
//! (`workflow-system/product/arch/agent-clis.md` §A).
//!
//! ⚠️ **THIS MODULE IS THE ONE FUNNEL for "does this agent get X".** Every call site asks
//! [`agent_caps`] and never matches on the agent value itself. The recurring defect shape in this
//! repo is "a correct mechanism behind a caller that does not honor it", and one table is the
//! structural fix. The confinement is enforced, not just documented:
//! `src/state/__tests__/agentCapsFunnelGuard.test.ts` fails if any production Rust file outside
//! this directory contains the non-Claude agent's wire literal or its variant identifier. So
//! **per-agent data** that is not a capability (the binary name, the exit command, WP3) also
//! belongs here, as a method on [`Agent`], rather than as a constant at its call site.
//!
//! Mirrored by `src/state/agentCaps.ts`, row for row. `agentCaps.test.ts` reads THIS file and
//! asserts that the wire constants and the two caps literals below agree with the TS table, so
//! the two must change together. Keep [`CLAUDE_CAPS`] and [`AGY_CAPS`] as plain struct literals
//! of `true`/`false`: the tripwire parses them.
//!
//! Scope (YAGNI): one extra agent. A third basic-tier CLI is one more variant, one more wire
//! const and one more caps literal; nothing CC-specific is generalized here.

/// The wire value for Claude Code. Never written to `projects.json`: an absent `agent` key IS
/// Claude, so every pre-M19 row stays byte-identical.
pub const AGENT_CLAUDE: &str = "claude";
/// The wire value for Google's Antigravity CLI.
pub const AGENT_AGY: &str = "agy";

/// Which agent CLI a row runs. Stored on disk as an unvalidated string
/// (`config_store::Project::agent`) and turned into this type only by the read rule, so an
/// unknown value refuses ONE row rather than failing serde for the whole list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Agent {
    Claude,
    Agy,
}

impl Agent {
    /// Every agent this build knows, in wire order (Claude first).
    pub const ALL: [Agent; 2] = [Agent::Claude, Agent::Agy];

    /// The wire string (`projects.json`, IPC, the TS mirror).
    pub const fn as_wire(self) -> &'static str {
        match self {
            Agent::Claude => AGENT_CLAUDE,
            Agent::Agy => AGENT_AGY,
        }
    }

    /// Parse a wire string, **exactly**. No trimming and no case folding: a hand-edited
    /// `" agy"` or `"Agy"` is an unknown value, which refuses the row and says which value,
    /// instead of quietly running something the row does not literally name.
    pub fn from_wire(value: &str) -> Option<Agent> {
        match value {
            AGENT_CLAUDE => Some(Agent::Claude),
            AGENT_AGY => Some(Agent::Agy),
            _ => None,
        }
    }
}

/// The known wire values as user-facing text (`"claude" or "agy"`), for a refusal that names
/// what WOULD have worked. Lives here so no message elsewhere spells an agent out.
pub fn known_agents() -> String {
    Agent::ALL
        .iter()
        .map(|a| format!("\"{}\"", a.as_wire()))
        .collect::<Vec<_>>()
        .join(" or ")
}

/// What an agent gets. All true for Claude and all false for the basic tier (prior
/// `cc-first-other-agents-basic`). Field order and names are mirrored by `AgentCaps` in
/// `src/state/agentCaps.ts` (camelCase there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
// Only `remote` and `profiles` have a production reader at WP2 (the `config_store` invariants).
// Planned readers: `workflow` → the `workflow_applicable` 4th input (WP4); `model_override` and
// `session_restore_signal` → spawn / `announce` (WP3); `turn_markers` and `time_analytics` →
// the status and `time_store` paths (WP5); `supervisor` → `workspace_surfaces` (WP4). ⚠️ No
// `#[allow(dead_code)]` is needed or wanted: the derived `PartialEq` reads every field, so rustc
// never reports one unread (`tests/stale_dead_code_allows.rs` proved an attribute here stale).
pub struct AgentCaps {
    pub workflow: bool,
    pub model_override: bool,
    pub session_restore_signal: bool,
    pub turn_markers: bool,
    pub time_analytics: bool,
    pub supervisor: bool,
    pub remote: bool,
    pub profiles: bool,
}

/// Claude Code: everything Claudesk has ever built for it.
pub const CLAUDE_CAPS: AgentCaps = AgentCaps {
    workflow: true,
    model_override: true,
    session_restore_signal: true,
    turn_markers: true,
    time_analytics: true,
    supervisor: true,
    remote: true,
    profiles: true,
};

/// `agy` at the basic tier: a local terminal in the core shell, and nothing CC-specific.
pub const AGY_CAPS: AgentCaps = AgentCaps {
    workflow: false,
    model_override: false,
    session_restore_signal: false,
    turn_markers: false,
    time_analytics: false,
    supervisor: false,
    remote: false,
    profiles: false,
};

/// THE funnel. Ask this; never compare an agent value at a call site.
pub const fn agent_caps(agent: Agent) -> AgentCaps {
    match agent {
        Agent::Claude => CLAUDE_CAPS,
        Agent::Agy => AGY_CAPS,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(caps: AgentCaps) -> [bool; 8] {
        let AgentCaps {
            workflow,
            model_override,
            session_restore_signal,
            turn_markers,
            time_analytics,
            supervisor,
            remote,
            profiles,
        } = caps;
        [
            workflow,
            model_override,
            session_restore_signal,
            turn_markers,
            time_analytics,
            supervisor,
            remote,
            profiles,
        ]
    }

    #[test]
    fn agent_caps_truth_table() {
        // Mirrored by `agentCaps.test.ts` — change both or neither. The destructure in `all`
        // has no `..`, so a ninth field fails to compile here until this table covers it.
        assert_eq!(all(agent_caps(Agent::Claude)), [true; 8]);
        assert_eq!(all(agent_caps(Agent::Agy)), [false; 8]);
    }

    #[test]
    fn agent_wire_round_trips_and_parses_exactly() {
        for a in [Agent::Claude, Agent::Agy] {
            assert_eq!(Agent::from_wire(a.as_wire()), Some(a));
        }
        assert_eq!(AGENT_CLAUDE, "claude");
        assert_eq!(AGENT_AGY, "agy");
        for bad in ["", "Agy", " agy", "agy ", "CLAUDE", "codex"] {
            assert_eq!(Agent::from_wire(bad), None, "{bad:?} must be unknown");
        }
    }

    #[test]
    fn known_agents_names_every_agent() {
        assert_eq!(known_agents(), "\"claude\" or \"agy\"");
        for a in Agent::ALL {
            assert!(known_agents().contains(a.as_wire()));
        }
    }

    #[test]
    fn agent_wire_values_are_distinct() {
        assert_ne!(AGENT_CLAUDE, AGENT_AGY);
    }
}
