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
// cannot silently miss `AGENTS` and then read as "unknown" in `readAgent`. Insertion order is the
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
});

/** THE funnel. Ask this; never compare an agent value at a call site. */
export function agentCaps(agent: Agent): Readonly<AgentCaps> {
  switch (agent) {
    case AGENT_CLAUDE:
      return CLAUDE_CAPS;
    case AGENT_AGY:
      return AGY_CAPS;
  }
}

/** A row's agent by the read rule: a known agent, or the unknown value to refuse it with. */
export type AgentRead =
  | { kind: "known"; agent: Agent }
  | { kind: "unknown"; value: string };

/**
 * The read rule (Rust `Project::agent`): absent (`undefined` / `null`) → Claude; an exact wire
 * value → that agent; anything else → `unknown`, carrying the value so the refusal can name it.
 * No trimming or case folding, matching Rust `Agent::from_wire`.
 */
export function readAgent(stored: string | null | undefined): AgentRead {
  if (stored === undefined || stored === null) {
    return { kind: "known", agent: AGENT_CLAUDE };
  }
  const agent = AGENTS.find((a) => a === stored);
  return agent === undefined
    ? { kind: "unknown", value: stored }
    : { kind: "known", agent };
}
