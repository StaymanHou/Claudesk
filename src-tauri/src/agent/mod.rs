//! M19 — the **agent axis**: which agent CLI a workspace runs in its left half
//! (`workflow-system/product/arch/agent-clis.md` §A).
//!
//! ⚠️ **THIS MODULE IS THE ONE FUNNEL for "does this agent get X".** Every call site asks
//! [`agent_caps`] and never matches on the agent value itself. The recurring defect shape in this
//! repo is "a correct mechanism behind a caller that does not honor it", and one table is the
//! structural fix. The confinement is enforced, not just documented:
//! `src/state/__tests__/agentCapsFunnelGuard.test.ts` fails if any production Rust file outside
//! this directory names EITHER agent's variant or consts (or the non-Claude wire literal). Even
//! "absent means Claude" is stated here ([`Agent::from_stored`] / [`Agent::to_stored`]). So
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

use std::time::Duration;

pub mod availability;

/// The wire value for Claude Code. Never written to `projects.json`: an absent `agent` key IS
/// Claude, so every pre-M19 row stays byte-identical.
pub const AGENT_CLAUDE: &str = "claude";
/// The wire value for Google's Antigravity CLI.
pub const AGENT_AGY: &str = "agy";

/// Which agent CLI a row runs. Stored on disk as an unvalidated string
/// (`config_store::Project::agent`) and turned into this type only by the read rule, so an
/// unknown value can never fail serde for the whole list (it reads as Claude Code, M19 WP4).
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
    /// `" agy"` or `"Agy"` is an unknown value. The SETTER refuses unknown input (naming it);
    /// a STORED unknown value reads as Claude Code ([`Agent::from_stored`], M19 WP4).
    pub fn from_wire(value: &str) -> Option<Agent> {
        match value {
            AGENT_CLAUDE => Some(Agent::Claude),
            AGENT_AGY => Some(Agent::Agy),
            _ => None,
        }
    }

    /// The `projects.json` read rule (`arch/agent-clis.md` §A): a known wire value is that agent;
    /// an ABSENT key, or any value this build does not know, is the default agent (Claude Code).
    ///
    /// ⚠️ **REVERSED at M19 WP4 (operator, Phase 2 verify-human, 2026-12-02: "just make claude
    /// the default" → "run it as Claude Code").** WP2 refused an unknown value (naming it) rather
    /// than run a different agent than the row names; the operator chose to run Claude Code
    /// instead. An unknown value can only come from a hand edit or a newer Claudesk's file, and
    /// it still never fails serde for the whole list (the field stays an unvalidated string).
    /// Input from the UI is still parsed strictly ([`Agent::from_wire`] in the setter).
    ///
    /// ⚠️ This lives here, not in `config_store`, because "absent means Claude" is a statement
    /// about the Claude agent, and the funnel guard bans naming that variant outside this module.
    pub fn from_stored(stored: Option<&str>) -> Agent {
        stored
            .and_then(Agent::from_wire)
            .unwrap_or(Agent::default_agent())
    }

    /// The inverse of [`Agent::from_stored`]: what to write to the row's `agent` key. The default
    /// agent is written as an ABSENT key (`None`), so switching a row back restores its
    /// byte-identical pre-M19 form; every other agent is written as its wire value.
    pub fn to_stored(self) -> Option<&'static str> {
        if self == Agent::default_agent() {
            None
        } else {
            Some(self.as_wire())
        }
    }

    /// The agent a row runs when it names none: Claude (CC-first). Private, so the only ways to
    /// reach it from outside are [`Agent::from_stored`] / [`Agent::to_stored`] /
    /// [`Agent::for_absent_key`].
    const fn default_agent() -> Agent {
        Agent::Claude
    }

    /// M19 WP4 — the absent-key agent as a plain value, for a caller that holds NO row but needs
    /// the workflow funnel's agent input: the remote paths (the Docs poller, the remote open
    /// check). ⚠️ Only correct where the §A invariant already guarantees it: a remote row can
    /// only run an agent with the `remote` cap, and the store and the spawn both refuse any other
    /// (`check_agent_invariants`, `check_agent_target`). Never a substitute for reading a row.
    pub const fn for_absent_key() -> Agent {
        Agent::default_agent()
    }
}

/// How an agent CLI takes a permission posture on its command line. A PROPERTY, so `cc_session`
/// builds argv by reading it and never compares agents (the funnel rule).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionFlag {
    /// `--permission-mode <value>` for every mode (Claude Code; `None` at the call site, a listed
    /// profile, omits it).
    ModeValue,
    /// This flag, present iff the app-global mode is `BypassPermissions`; any other mode adds
    /// nothing and leaves the CLI's own default (`agy`: `--mode auto`).
    BypassOnly(&'static str),
}

/// How an agent CLI resumes a conversation on its command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResumeFlag {
    /// `--continue`: the CLI finds the directory's last conversation itself (Claude Code).
    Continue,
    /// `<flag_prefix><id>`: Claudesk names the conversation explicitly. ⚠️ `agy -c` falls back
    /// to an ANCESTOR directory's conversation (WP1 P3), so the id comes from an EXACT-key lookup
    /// in `cache_from_home` (a JSON object `{ "<absolute project path>": "<conversation id>" }`,
    /// relative to `$HOME`), never from the CLI's own "continue".
    ConversationId {
        flag_prefix: &'static str,
        cache_from_home: &'static str,
    },
}

/// Everything `cc_session` needs to spawn and tear down one agent's CLI. Per-agent DATA, not a
/// capability; lives here because the funnel guard confines both agents' names to this module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AgentCli {
    /// `argv[0]`, resolved on the captured login PATH (`env_path`).
    pub binary: &'static str,
    /// Typed (plus CR) before the SIGHUP→SIGKILL teardown.
    pub exit_command: &'static str,
    /// How long the teardown waits for the process to exit after `exit_command`, before
    /// SIGHUP. Sized to the agent's measured clean-shutdown time.
    pub exit_window: Duration,
    /// How long it waits after SIGHUP before SIGKILL. Sized to the agent's measured
    /// shutdown-on-hangup time, so a busy session that ignored `exit_command` is not killed
    /// halfway through its own hangup handler.
    pub hup_grace: Duration,
    /// Shown verbatim when the binary is not on PATH. Never a fallback to another agent.
    pub not_found: &'static str,
    pub permission: PermissionFlag,
    pub resume: ResumeFlag,
    /// The env var whose value is this app's hook socket, set on the spawn so the agent's hook
    /// script can tell Claudesk's own sessions from others (`arch/agent-clis.md` §C). Claude Code
    /// needs none: its hook reports `session_id` and Claudesk matches on that.
    pub hook_socket_env: Option<&'static str>,
    /// M19 WP4 — how the picker decides this CLI is usable (`availability`, arch §G).
    pub availability: availability::Availability,
    /// M19 WP6 — the hooks file Claudesk registers this CLI's status hook in, when the CLI has
    /// one of its own (`arch/agent-clis.md` §C). Claude Code has none HERE: its registration is
    /// `hook_install`'s original `~/.claude/settings.json` path, unchanged since M3.
    pub hook_registration: Option<HookRegistration>,
}

/// M19 WP6 — one agent CLI's status-hook registration in a hooks file whose root is an object of
/// NAMED entries (`agy`'s `hooks.json`: `{ "<name>": { "<Event>": [ … ] } }`). Per-agent DATA,
/// here because the funnel guard confines the agent's name to this module; the merge itself is
/// `hook_install::named_entry` and knows no agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookRegistration {
    /// The hooks file, relative to `$HOME`. It is GLOBAL: every session of the CLI on this Mac
    /// loads it (arch §C, R-9).
    pub file_from_home: &'static str,
    /// The bundled script, as a Tauri resource path (`tauri.conf.json` `bundle.resources`).
    pub script_resource: &'static str,
    /// What the production identity registers as.
    pub prod: RegistrationNames,
    /// What the dev identity (`com.claudesk.app.dev`) registers as. Distinct from `prod` in
    /// BOTH names, so a dev build and an installed build each own one entry and one deployed
    /// script, and never touch the other's.
    pub dev: RegistrationNames,
    /// The registered events, in the order they are written.
    pub events: &'static [HookEventSpec],
    /// Each handler's `timeout`, in SECONDS (WP6 P1: `agy` reads seconds).
    pub timeout_secs: u64,
}

/// The entry name and the deployed script basename for one identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistrationNames {
    /// The named entry's key in the hooks file.
    pub entry: &'static str,
    /// The script's file name in the app-data dir.
    pub script: &'static str,
}

/// One registered event. ⚠️ The shape is PER EVENT (WP6 P1, confirmed by `agy`'s own
/// `hooks.md`): an event with a `matcher` takes groups `[{matcher, hooks:[handler]}]`; one
/// without takes a FLAT list `[handler]`. `agy` refuses the grouped shape on a flat event
/// ("command hook must specify 'command'").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookEventSpec {
    pub event: &'static str,
    pub matcher: Option<&'static str>,
}

impl HookRegistration {
    /// The names THIS identity registers under: `dev` for the dev build, `prod` otherwise. The
    /// caller passes the one dev/prod decision (`hook_install::commands::is_dev_identity`), so
    /// every per-identity name in the app follows from the same rule.
    pub const fn names(&self, dev: bool) -> RegistrationNames {
        if dev {
            self.dev
        } else {
            self.prod
        }
    }
}

/// `agy`'s registered events (arch §C): the turn start and end, plus the `ask_question` pair.
/// ⚠️ The matcher stays `^ask_question$`, never `.*`: a `PreToolUse` hook fails CLOSED, and
/// the file is global, so the blast radius is one tool (R-9).
const AGY_HOOK_EVENTS: &[HookEventSpec] = &[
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

const CLAUDE_CLI: AgentCli = AgentCli {
    binary: "claude",
    exit_command: "/exit",
    // Unchanged since M10.5 WP3 (`cc_session::DEFAULT_KILL_TIMING`; a test pins the equality).
    exit_window: Duration::from_millis(500),
    hup_grace: Duration::from_millis(300),
    not_found: "Claude Code (`claude`) was not found on your PATH. \
Install it and make sure `claude` runs in your shell, then click Retry. \
Install docs: https://docs.claude.com/en/docs/claude-code/setup",
    permission: PermissionFlag::ModeValue,
    resume: ResumeFlag::Continue,
    hook_socket_env: None,
    // CC-first: never probed. A missing `claude` is reported at spawn, as it always was.
    availability: availability::Availability::Assumed,
    hook_registration: None,
};

const AGY_CLI: AgentCli = AgentCli {
    binary: AGENT_AGY,
    // ✅ WP1 P2: `/exit` + CR exits 0.
    exit_command: "/exit",
    // ⚠️ Measured live on agy 1.5.21 at WP3 Phase 2 verify-self (idle, no conversation): `/exit`
    // → exit 0 in 303 / 380 / 589 ms standalone and up to 1112 ms inside Claudesk (397 / 1112 /
    // 820 ms); SIGHUP → exit 0 in 352 / 563 ms. Claude's 500 ms / 300 ms cut both short (closes
    // fell through to SIGHUP, and SIGKILL would land mid-hangup). Operator-accepted tradeoff: a
    // BUSY agy close can take up to ~2.5 s before SIGKILL.
    exit_window: Duration::from_millis(1500),
    hup_grace: Duration::from_millis(1000),
    not_found: "The Antigravity CLI (`agy`) was not found on your PATH. \
Install it and make sure `agy` runs in your shell, then click Retry. \
Claudesk never starts Claude Code in its place.",
    permission: PermissionFlag::BypassOnly("--dangerously-skip-permissions"),
    resume: ResumeFlag::ConversationId {
        flag_prefix: "--conversation=",
        cache_from_home: ".gemini/antigravity-cli/cache/last_conversations.json",
    },
    hook_socket_env: Some("CLAUDESK_AGY_SOCK"),
    // ✅ WP1 R-7: 1.5.4 added `hookEventName` / `cwd` / `toolCall.id` to hook input.
    availability: availability::Availability::VersionAtLeast(1, 5, 4),
    // ✅ WP6 P1 (1.5.22): `fullyIdle` and `ask_question` need nothing newer, so the floor stays.
    hook_registration: Some(HookRegistration {
        file_from_home: ".gemini/config/hooks.json",
        script_resource: "resources/claudesk-agy-hook.pl",
        prod: RegistrationNames {
            entry: "claudesk",
            script: "claudesk-agy-hook.pl",
        },
        dev: RegistrationNames {
            entry: "claudesk-dev",
            script: "claudesk-agy-hook-dev.pl",
        },
        events: AGY_HOOK_EVENTS,
        timeout_secs: 5,
    }),
};

impl Agent {
    /// This agent's CLI descriptor. See [`AgentCli`].
    pub const fn cli(self) -> &'static AgentCli {
        match self {
            Agent::Claude => &CLAUDE_CLI,
            Agent::Agy => &AGY_CLI,
        }
    }
}

/// M19 WP5 — which agent wrote a hook line, parsed from its `agent` tag ONCE, when the line is
/// deserialized (`HookEvent::agent`, `arch/agent-clis.md` §C). Absent or `""` → untagged
/// (Claude Code: every CC hook line carries no tag). A known wire value → that agent. Any other
/// value → unknown, whose line is DROPPED everywhere: no state, no route, no turn marker,
/// no time row.
///
/// A type rather than a string so a consumer cannot forget that rule: the only way to an [`Agent`]
/// is [`Self::agent`], which has none to give for an unknown tag.
///
/// ⚠️ Deliberately NOT [`Agent::from_stored`]'s rule (unknown → Claude). A row's unknown value
/// comes from a hand edit and running Claude Code is the operator's ruling (WP4); a hook line's
/// unknown tag comes from another CLI's script, and reading it as Claude Code would push a foreign
/// vocabulary into CC's arms (the `Notification` fallback would light a dot blue).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HookAgent(HookTag);

/// [`HookAgent`]'s parsed tag. Private, so no consumer can match past [`HookAgent::agent`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum HookTag {
    #[default]
    Untagged,
    Known(Agent),
    /// The tag as sent, for the log line only ([`HookAgent::tag`]).
    Unknown(String),
}

impl HookAgent {
    /// The parse rule. `""` reads as absent, like `HookEvent::origin`. An untagged line is also
    /// the `Default`.
    pub fn from_tag(tag: Option<&str>) -> HookAgent {
        HookAgent(match tag.filter(|t| !t.is_empty()) {
            None => HookTag::Untagged,
            Some(tag) => Agent::from_wire(tag)
                .map_or_else(|| HookTag::Unknown(tag.to_string()), HookTag::Known),
        })
    }

    /// The agent that wrote the line, or `None` for one this build does not know: drop the line.
    pub fn agent(&self) -> Option<Agent> {
        match &self.0 {
            HookTag::Untagged => Some(Agent::default_agent()),
            HookTag::Known(agent) => Some(*agent),
            HookTag::Unknown(_) => None,
        }
    }

    /// The tag the line carried (`None` when untagged), for `status-channel.log`. Never decide on
    /// it: ask [`Self::agent`].
    pub fn tag(&self) -> Option<&str> {
        match &self.0 {
            HookTag::Untagged => None,
            HookTag::Known(agent) => Some(agent.as_wire()),
            HookTag::Unknown(tag) => Some(tag),
        }
    }
}

impl<'de> serde::Deserialize<'de> for HookAgent {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        <Option<String> as serde::Deserialize>::deserialize(d)
            .map(|tag| HookAgent::from_tag(tag.as_deref()))
    }
}

/// M19 WP5 — what one hook event means to the status machine, before the machine turns it into a
/// state. Kept free of `status_broadcaster` types so this module depends on nothing downstream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookSignal {
    /// The agent is working.
    Running,
    /// The agent is waiting on the operator.
    AwaitingInput,
    /// The turn ended. Idle, or BackgroundWork when the line says work is still outstanding
    /// (`agy`: `fully_idle: false`); an absent flag reads as Idle.
    TurnStop,
}

/// One row of a foreign hook vocabulary: the raw event name, the tool it must name (or any tool,
/// for `None`), and its signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookRow {
    pub event: &'static str,
    pub tool: Option<&'static str>,
    pub signal: HookSignal,
}

/// M19 WP5 — how an agent's hook lines map to the status machine (`arch/agent-clis.md` §C).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookVocabulary {
    /// The status machine's own arms: Claude Code's hook events, unchanged since M3.
    Native,
    /// A foreign vocabulary: EXACTLY these rows. ⚠️ An event no row matches is no update, and it
    /// never falls through to the native arms (CC's "unlisted `Notification` → AwaitingInput" is
    /// the wrong default for another CLI's events).
    Table(&'static [HookRow]),
}

/// `agy`'s hook rows (§C's table; WP1 P1 captured every name on 1.5.21). `PostInvocation`,
/// `SessionStart` and every other tool's Pre/Post are deliberately absent: no update.
const AGY_HOOK_ROWS: &[HookRow] = &[
    HookRow {
        event: "PreInvocation",
        tool: None,
        signal: HookSignal::Running,
    },
    HookRow {
        event: "PreToolUse",
        tool: Some("ask_question"),
        signal: HookSignal::AwaitingInput,
    },
    // The answer-resume signal: the question was answered and the agent carries on.
    HookRow {
        event: "PostToolUse",
        tool: Some("ask_question"),
        signal: HookSignal::Running,
    },
    HookRow {
        event: "Stop",
        tool: None,
        signal: HookSignal::TurnStop,
    },
];

impl Agent {
    /// This agent's hook vocabulary. See [`HookVocabulary`].
    pub const fn hook_vocabulary(self) -> HookVocabulary {
        match self {
            Agent::Claude => HookVocabulary::Native,
            Agent::Agy => HookVocabulary::Table(AGY_HOOK_ROWS),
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
// ⚠️ No `#[allow(dead_code)]` is needed or wanted, even for a field with no production reader yet:
// the derived `PartialEq` reads every field, so rustc never reports one unread
// (`tests/stale_dead_code_allows.rs` proved an attribute here stale).
pub struct AgentCaps {
    pub workflow: bool,
    pub model_override: bool,
    pub session_restore_signal: bool,
    pub turn_markers: bool,
    pub time_analytics: bool,
    pub supervisor: bool,
    pub remote: bool,
    pub profiles: bool,
    /// Claude Code Remote Control (`/rc`), turned on from the paired phone.
    pub remote_control: bool,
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
    remote_control: true,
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
    remote_control: false,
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

    fn all(caps: AgentCaps) -> [bool; 9] {
        let AgentCaps {
            workflow,
            model_override,
            session_restore_signal,
            turn_markers,
            time_analytics,
            supervisor,
            remote,
            profiles,
            remote_control,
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
            remote_control,
        ]
    }

    #[test]
    fn agent_caps_truth_table() {
        // Mirrored by `agentCaps.test.ts` — change both or neither. The destructure in `all`
        // has no `..`, so a tenth field fails to compile here until this table covers it.
        assert_eq!(all(agent_caps(Agent::Claude)), [true; 9]);
        assert_eq!(all(agent_caps(Agent::Agy)), [false; 9]);
    }

    /// Ties [`Agent::ALL`] to the enum (WP2 review MINOR): a variant missing from `ALL` would
    /// compile, pass the round trip (which iterates `ALL`), and then read as "unknown" at runtime.
    /// No dependency gives an enum's variant count, so this counts the variants in the enum's own
    /// source text and requires `ALL` to list exactly that many, each once.
    #[test]
    fn agent_all_lists_every_variant_exactly_once() {
        let src = include_str!("mod.rs");
        let body = src
            .split("pub enum Agent {")
            .nth(1)
            .and_then(|rest| rest.split('}').next())
            .expect("the Agent enum must exist");
        let variants: Vec<&str> = body
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with("//") && !l.starts_with('#'))
            .collect();
        assert!(variants.len() >= 2, "non-vacuity: parsed {variants:?}");
        assert_eq!(
            Agent::ALL.len(),
            variants.len(),
            "Agent::ALL must list every variant of the enum ({variants:?})"
        );
        for (i, a) in Agent::ALL.iter().enumerate() {
            assert!(
                !Agent::ALL[..i].contains(a),
                "{a:?} is listed twice in Agent::ALL"
            );
        }
    }

    #[test]
    fn from_stored_absent_and_unknown_are_claude() {
        // M19 WP4 (operator ruling): an unknown stored value runs Claude Code, like an absent key.
        assert_eq!(Agent::from_stored(None), Agent::Claude);
        for a in Agent::ALL {
            assert_eq!(Agent::from_stored(Some(a.as_wire())), a);
        }
        for bad in ["", "Agy", " agy", "codex"] {
            assert_eq!(Agent::from_stored(Some(bad)), Agent::Claude, "{bad:?}");
        }
    }

    #[test]
    fn to_stored_writes_claude_as_absent_and_round_trips() {
        assert_eq!(Agent::Claude.to_stored(), None);
        assert_eq!(Agent::Agy.to_stored(), Some(AGENT_AGY));
        for a in Agent::ALL {
            assert_eq!(Agent::from_stored(a.to_stored()), a);
        }
    }

    #[test]
    fn agent_wire_round_trips_and_parses_exactly() {
        for a in Agent::ALL {
            assert_eq!(Agent::from_wire(a.as_wire()), Some(a));
        }
        assert_eq!(AGENT_CLAUDE, "claude");
        assert_eq!(AGENT_AGY, "agy");
        for bad in ["", "Agy", " agy", "agy ", "CLAUDE", "codex"] {
            assert_eq!(Agent::from_wire(bad), None, "{bad:?} must be unknown");
        }
    }

    #[test]
    fn cli_descriptors_match_the_design() {
        let c = Agent::Claude.cli();
        assert_eq!(c.binary, "claude");
        assert_eq!(c.exit_command, "/exit");
        assert_eq!(c.permission, PermissionFlag::ModeValue);
        assert_eq!(c.resume, ResumeFlag::Continue);
        assert_eq!(c.hook_socket_env, None);
        assert!(c.not_found.contains("`claude`"));

        let a = Agent::Agy.cli();
        assert_eq!(a.binary, AGENT_AGY);
        // WP1 P2: `/exit` + CR exits 0 on agy 1.5.21.
        assert_eq!(a.exit_command, "/exit");
        assert_eq!(
            a.permission,
            PermissionFlag::BypassOnly("--dangerously-skip-permissions")
        );
        // ⚠️ Never `-c`/`--continue` (WP1 P3: ancestor fallback).
        assert_eq!(
            a.resume,
            ResumeFlag::ConversationId {
                flag_prefix: "--conversation=",
                cache_from_home: ".gemini/antigravity-cli/cache/last_conversations.json",
            }
        );
        assert_eq!(a.hook_socket_env, Some("CLAUDESK_AGY_SOCK"));
        // Above the slowest measured agy shutdowns: 1112 ms on `/exit` (in-app), 563 ms on SIGHUP.
        assert!(
            a.exit_window > Duration::from_millis(1112),
            "{:?}",
            a.exit_window
        );
        assert!(
            a.hup_grace > Duration::from_millis(563),
            "{:?}",
            a.hup_grace
        );
        assert!(a.not_found.contains("`agy`"));
        assert!(!a.not_found.contains("`claude`"));
    }

    #[test]
    /// M19 WP6 — the `agy` hook registration (arch §C). Claude Code registers through its own
    /// `~/.claude/settings.json` path, so it carries none here.
    fn hook_registrations_match_the_design() {
        assert_eq!(Agent::Claude.cli().hook_registration, None);
        let r = Agent::Agy
            .cli()
            .hook_registration
            .expect("agy registers a status hook");
        assert_eq!(r.file_from_home, ".gemini/config/hooks.json");
        assert_eq!(r.script_resource, "resources/claudesk-agy-hook.pl");
        assert_eq!(
            r.names(false),
            RegistrationNames {
                entry: "claudesk",
                script: "claudesk-agy-hook.pl"
            }
        );
        assert_eq!(
            r.names(true),
            RegistrationNames {
                entry: "claudesk-dev",
                script: "claudesk-agy-hook-dev.pl"
            }
        );
        // The two identities share NEITHER name, so neither build can adopt the other's entry.
        assert_ne!(r.prod.entry, r.dev.entry);
        assert_ne!(r.prod.script, r.dev.script);
        assert_eq!(r.timeout_secs, 5);
        let events: Vec<_> = r.events.iter().map(|e| (e.event, e.matcher)).collect();
        assert_eq!(
            events,
            [
                ("PreInvocation", None),
                ("PreToolUse", Some("^ask_question$")),
                ("PostToolUse", Some("^ask_question$")),
                ("Stop", None),
            ]
        );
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

    #[test]
    fn a_hook_tag_absent_is_claude_known_is_itself_unknown_is_dropped() {
        for untagged in [None, Some("")] {
            let hook = HookAgent::from_tag(untagged);
            assert_eq!(hook, HookAgent::default());
            assert_eq!((hook.agent(), hook.tag()), (Some(Agent::Claude), None));
        }
        for a in Agent::ALL {
            let hook = HookAgent::from_tag(Some(a.as_wire()));
            assert_eq!((hook.agent(), hook.tag()), (Some(a), Some(a.as_wire())));
        }
        // ⚠️ Unlike `from_stored`: an unknown tag is NOT Claude. The log still names it.
        for bad in ["Agy", " agy", "codex", "CLAUDE"] {
            let hook = HookAgent::from_tag(Some(bad));
            assert_eq!((hook.agent(), hook.tag()), (None, Some(bad)));
        }
    }

    #[test]
    fn hook_vocabularies_match_the_design() {
        assert_eq!(Agent::Claude.hook_vocabulary(), HookVocabulary::Native);
        let HookVocabulary::Table(rows) = Agent::Agy.hook_vocabulary() else {
            panic!("agy must have a table vocabulary");
        };
        // arch/agent-clis.md §C, row for row.
        let got: Vec<(&str, Option<&str>, HookSignal)> =
            rows.iter().map(|r| (r.event, r.tool, r.signal)).collect();
        assert_eq!(
            got,
            vec![
                ("PreInvocation", None, HookSignal::Running),
                (
                    "PreToolUse",
                    Some("ask_question"),
                    HookSignal::AwaitingInput
                ),
                ("PostToolUse", Some("ask_question"), HookSignal::Running),
                ("Stop", None, HookSignal::TurnStop),
            ]
        );
    }
}
