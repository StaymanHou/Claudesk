import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import {
  AGENTS,
  AGENT_AGY,
  AGENT_CLAUDE,
  agentCaps,
  defaultAgent,
  readAgent,
  type AgentCaps,
} from "../agentCaps";

// M19 WP2 — the agent caps table, and its FE↔BE mirror tripwire.
//
// The Rust table (`src-tauri/src/agent/mod.rs`) and this one are declared twice. Without the
// tripwire below, a Rust-side change leaves this suite green while the two surfaces disagree
// about what an agent gets (the gap `announceWireVocabulary.test.ts` measured for the announce
// vocabulary). Codegen would remove the duplication but is a real dependency; this is a
// tripwire and says so.

const RUST_SOURCE = fileURLToPath(
  new URL("../../../src-tauri/src/agent/mod.rs", import.meta.url),
);

const FIELDS: readonly (keyof AgentCaps)[] = [
  "workflow",
  "modelOverride",
  "sessionRestoreSignal",
  "turnMarkers",
  "timeAnalytics",
  "supervisor",
  "remote",
  "profiles",
  "remoteControl",
];

const camel = (snake: string): string =>
  snake.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());

/** `pub const <NAME>: &str = "<value>";` */
function rustStrConst(name: string, src: string): string {
  const m = new RegExp(
    `pub const ${name}\\s*:\\s*&str\\s*=\\s*"([^"]*)"\\s*;`,
  ).exec(src);
  if (m === null) {
    throw new Error(
      `no 'pub const ${name}: &str = "…";' in agent/mod.rs — renamed or reshaped. ` +
        `Update this tripwire deliberately; it is what keeps the agent wire values in sync.`,
    );
  }
  return m[1];
}

/** `pub const <NAME>: AgentCaps = AgentCaps { field: bool, … };` → camelCase field map. */
function rustCaps(name: string, src: string): Record<string, boolean> {
  const m = new RegExp(
    `pub const ${name}\\s*:\\s*AgentCaps\\s*=\\s*AgentCaps\\s*\\{([^}]*)\\}\\s*;`,
  ).exec(src);
  if (m === null) {
    throw new Error(
      `no 'pub const ${name}: AgentCaps = AgentCaps { … };' in agent/mod.rs — keep the caps ` +
        `as plain struct literals of true/false, or update this tripwire deliberately.`,
    );
  }
  const body = m[1].replace(/\/\/[^\n]*/g, "");
  const out: Record<string, boolean> = {};
  for (const field of body.split(",")) {
    const t = field.trim();
    if (t === "") continue;
    const f = /^([a-z_]+)\s*:\s*(true|false)$/.exec(t);
    if (f === null) {
      throw new Error(
        `unparseable caps field in ${name}: ${JSON.stringify(t)}`,
      );
    }
    out[camel(f[1])] = f[2] === "true";
  }
  return out;
}

describe("agentCaps — the truth table", () => {
  it("Claude gets every capability; the basic tier gets none", () => {
    // Mirrored by Rust `agent_caps_truth_table` — change both or neither.
    for (const f of FIELDS) {
      expect(agentCaps(AGENT_CLAUDE)[f], f).toBe(true);
      expect(agentCaps(AGENT_AGY)[f], f).toBe(false);
    }
    expect(Object.keys(agentCaps(AGENT_CLAUDE)).sort()).toEqual(
      [...FIELDS].sort(),
    );
    expect(Object.keys(agentCaps(AGENT_AGY)).sort()).toEqual(
      [...FIELDS].sort(),
    );
  });

  it("the tables are frozen, so no caller can grant a capability by mutation", () => {
    for (const a of AGENTS) expect(Object.isFrozen(agentCaps(a))).toBe(true);
  });

  it("AGENTS lists both agents, Claude first", () => {
    expect(AGENTS).toEqual([AGENT_CLAUDE, AGENT_AGY]);
  });
});

describe("readAgent — the read rule (Rust `Agent::from_stored`)", () => {
  it("absent reads as the default agent (Claude Code)", () => {
    expect(defaultAgent()).toBe(AGENT_CLAUDE);
    expect(readAgent(undefined)).toBe(AGENT_CLAUDE);
    expect(readAgent(null)).toBe(AGENT_CLAUDE);
  });

  it("each exact wire value reads as that agent", () => {
    for (const a of AGENTS) {
      expect(readAgent(a)).toBe(a);
    }
  });

  it("anything else reads as Claude Code too — no trim, no case fold (M19 WP4 operator ruling)", () => {
    for (const bad of ["", "codex", " " + AGENT_AGY, AGENT_AGY.toUpperCase()]) {
      expect(readAgent(bad)).toBe(AGENT_CLAUDE);
    }
  });
});

describe("the agent axis agrees across the FE↔BE boundary", () => {
  const src = readFileSync(RUST_SOURCE, "utf8");

  it("the Rust source is actually readable (non-vacuity guard)", () => {
    expect(src.length).toBeGreaterThan(500);
    expect(src).toContain("pub const CLAUDE_CAPS");
    expect(src).toContain("pub const AGY_CAPS");
  });

  it("the wire values match", () => {
    expect(rustStrConst("AGENT_CLAUDE", src)).toBe(AGENT_CLAUDE);
    expect(rustStrConst("AGENT_AGY", src)).toBe(AGENT_AGY);
  });

  it("CLAUDE_CAPS matches agentCaps(claude), field for field, both directions", () => {
    expect(rustCaps("CLAUDE_CAPS", src)).toEqual({
      ...agentCaps(AGENT_CLAUDE),
    });
  });

  it("AGY_CAPS matches agentCaps(agy), field for field, both directions", () => {
    expect(rustCaps("AGY_CAPS", src)).toEqual({ ...agentCaps(AGENT_AGY) });
  });

  it("the Rust struct declares exactly the TS fields", () => {
    const m = /pub struct AgentCaps\s*\{([^}]*)\}/.exec(src);
    expect(m, "pub struct AgentCaps { … } not found").not.toBeNull();
    const fields = [...m![1].matchAll(/pub\s+([a-z_]+)\s*:\s*bool/g)].map((x) =>
      camel(x[1]),
    );
    expect(fields).toEqual([...FIELDS]);
  });
});
