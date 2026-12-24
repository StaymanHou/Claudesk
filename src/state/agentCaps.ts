// M19 — the agent axis, frontend half (`workflow-system/product/arch/agent-clis.md` §A).
//
// ⚠️ THE ONE FUNNEL for "does this agent get X". Every call site asks `agentCaps(agent)` and
// never compares an agent value itself. `agentCapsFunnelGuard.test.ts` enforces it: no
// production file outside this one may contain EITHER agent's wire literal or its `AGENT_*`
// const (found by the TypeScript parser, so comments never count). Per-agent DATA that is not a capability
// (a display label, the `<select>` option list) is exported from here too.
//
// Mirrors `src-tauri/src/agent/mod.rs` row for row. `agentCaps.test.ts` reads that file and
// asserts the wire constants and the two caps literals agree with this table, so the two change
// together. Field names are the Rust ones in camelCase.

/** The wire value for Claude Code (Rust `AGENT_CLAUDE`). An absent row field means this. */
export const AGENT_CLAUDE = "claude";
/** The wire value for Google's Antigravity CLI (Rust `AGENT_AGY`). */
export const AGENT_AGY = "agy";

/** Which agent CLI a row runs. Mirrors Rust `Agent { Claude, Agy }`. */
export type Agent = typeof AGENT_CLAUDE | typeof AGENT_AGY;

// ⚠️ `AGENTS` is DERIVED from this record, never hand-listed (WP2 review MINOR): `satisfies
// Record<Agent, true>` makes a new `Agent` member a compile error here until it is listed, so it
// cannot silently miss `AGENTS` and then read as the default agent in `readAgent`. Insertion order is the
// list order.
const AGENT_SET = {
  [AGENT_CLAUDE]: true,
  [AGENT_AGY]: true,
} as const satisfies Record<Agent, true>;

/** Every agent, in the order a picker would list them (Claude first: CC-first). */
export const AGENTS: readonly Agent[] = Object.freeze(
  Object.keys(AGENT_SET) as Agent[],
);

/** What an agent gets. Mirrors Rust `AgentCaps`. */
export interface AgentCaps {
  workflow: boolean;
  modelOverride: boolean;
  sessionRestoreSignal: boolean;
  turnMarkers: boolean;
  timeAnalytics: boolean;
  supervisor: boolean;
  remote: boolean;
  profiles: boolean;
  /** Claude Code Remote Control (`/rc`), turned on from the paired phone. */
  remoteControl: boolean;
}

const CLAUDE_CAPS: Readonly<AgentCaps> = Object.freeze({
  workflow: true,
  modelOverride: true,
  sessionRestoreSignal: true,
  turnMarkers: true,
  timeAnalytics: true,
  supervisor: true,
  remote: true,
  profiles: true,
  remoteControl: true,
});

const AGY_CAPS: Readonly<AgentCaps> = Object.freeze({
  workflow: false,
  modelOverride: false,
  sessionRestoreSignal: false,
  turnMarkers: false,
  timeAnalytics: false,
  supervisor: false,
  remote: false,
  profiles: false,
  remoteControl: false,
});

/**
 * M19 WP4 — the absent-key agent (Rust `Agent::default_agent`): what a row with no `agent` field
 * runs, and what a workspace opened with no row (the dev seed seam) carries.
 */
export function defaultAgent(): Agent {
  return AGENT_CLAUDE;
}

/** THE funnel. Ask this; never compare an agent value at a call site. */
export function agentCaps(agent: Agent): Readonly<AgentCaps> {
  switch (agent) {
    case AGENT_CLAUDE:
      return CLAUDE_CAPS;
    case AGENT_AGY:
      return AGY_CAPS;
  }
}

/**
 * The read rule (Rust `Agent::from_stored`): an exact known wire value → that agent; absent
 * (`undefined` / `null`) or ANY other value → the default agent (Claude Code). No trimming or
 * case folding, matching Rust `Agent::from_wire`.
 *
 * ⚠️ REVERSED at M19 WP4 (operator, Phase 2 verify-human, 2026-12-02: "run it as Claude Code"):
 * WP2 returned an `unknown` value so the picker could refuse the row; an unknown stored value
 * now simply runs Claude Code, on both sides of the IPC boundary.
 */
export function readAgent(stored: string | null | undefined): Agent {
  const agent = AGENTS.find((a) => a === stored);
  return agent ?? defaultAgent();
}

// ── M19 WP4 Phase 2 — per-agent DISPLAY data and availability (the picker's agent line) ─────
// ⚠️ Kept here, not at the call site: the funnel guard confines both agents' names to this file,
// so the labels and the `<select>`'s option list are funnel data like the caps.

const AGENT_LABEL = {
  [AGENT_CLAUDE]: "claude",
  [AGENT_AGY]: "agy",
} as const satisfies Record<Agent, string>;

/** The short name the picker's agent line and `<select>` show (the CLI's own binary name). */
export function agentLabel(agent: Agent): string {
  return AGENT_LABEL[agent];
}

/**
 * The inverse of the read rule (Rust `Agent::to_stored`): the absent-key agent is stored as NO
 * field (`null`), every other agent as its wire value. So switching a row back to Claude Code
 * restores its byte-identical pre-M19 form.
 */
export function toStored(agent: Agent): string | null {
  return agent === defaultAgent() ? null : agent;
}

/**
 * Which agents' CLIs are usable on this machine (Rust `agent::availability`), read ONCE per
 * picker mount (`agent_availability`). A missing key reads as unavailable.
 */
export type AgentAvailability = Readonly<Partial<Record<Agent, boolean>>>;

/** The agents the picker may offer, in `AGENTS` order. */
export function offeredAgents(
  availability: AgentAvailability,
): readonly Agent[] {
  return AGENTS.filter((a) => availability[a] === true);
}
