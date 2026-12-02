import { describe, expect, it } from "vitest";
import { AGENT_AGY, AGENT_CLAUDE } from "../../../state/agentCaps";
import {
  AGENT_LINE_PREFIX,
  agentLineFor,
  agentSwitchLosses,
  agentSwitchSpec,
} from "../agentLine";

// M19 WP4 Phase 2 — the agent line's rules as a value (D2 / D5, as revised at Phase 2
// verify-human: every offered agent is selectable, an unknown value is Claude Code).

const BOTH = { [AGENT_CLAUDE]: true, [AGENT_AGY]: true } as const;
const CC_ONLY = { [AGENT_CLAUDE]: true } as const;
const base = {
  stored: null as string | null,
  remote: false,
  open: false,
  availability: BOTH as Record<string, boolean>,
};

describe("agentLineFor", () => {
  it("a remote row never has an agent line", () => {
    expect(agentLineFor({ ...base, remote: true }).kind).toBe("none");
    expect(
      agentLineFor({ ...base, remote: true, stored: AGENT_AGY }).kind,
    ).toBe("none");
  });

  it("a Claude Code row shows the line only when another agent is offered", () => {
    expect(agentLineFor({ ...base, availability: CC_ONLY }).kind).toBe("none");
    expect(agentLineFor({ ...base, availability: {} }).kind).toBe("none");
    expect(agentLineFor(base)).toMatchObject({
      kind: "line",
      agent: AGENT_CLAUDE,
      text: `${AGENT_LINE_PREFIX}claude`,
      isDefault: true,
      editable: true,
    });
  });

  it("an agy row shows its line even when agy is not offered, read-only", () => {
    expect(
      agentLineFor({ ...base, stored: AGENT_AGY, availability: CC_ONLY }),
    ).toMatchObject({
      kind: "line",
      agent: AGENT_AGY,
      text: `${AGENT_LINE_PREFIX}agy`,
      isDefault: false,
      editable: false,
    });
  });

  it("an open project's line is read-only (D2)", () => {
    expect(agentLineFor({ ...base, open: true })).toMatchObject({
      kind: "line",
      editable: false,
    });
    expect(
      agentLineFor({ ...base, stored: AGENT_AGY, open: true }),
    ).toMatchObject({ kind: "line", editable: false });
  });

  it("the options are every offered agent, in order, none disabled", () => {
    const line = agentLineFor(base);
    expect(line.kind === "line" && line.options).toEqual([
      { agent: AGENT_CLAUDE, label: "claude" },
      { agent: AGENT_AGY, label: "agy" },
    ]);
  });

  it("an UNKNOWN stored agent is Claude Code: no line unless another agent is offered", () => {
    expect(
      agentLineFor({ ...base, stored: "codex", availability: CC_ONLY }).kind,
    ).toBe("none");
    expect(agentLineFor({ ...base, stored: "codex" })).toMatchObject({
      kind: "line",
      agent: AGENT_CLAUDE,
      text: `${AGENT_LINE_PREFIX}claude`,
      isDefault: true,
    });
  });
});

// P2.verify-human.7 — confirm an agent switch that loses something (operator, 2026-12-02).
describe("agentSwitchLosses / agentSwitchSpec", () => {
  const ctx = {
    from: AGENT_CLAUDE,
    to: AGENT_AGY,
    profile: null as string | null,
    pendingResume: false,
  } as const;

  it("a switch that loses nothing asks nothing", () => {
    expect(agentSwitchLosses(ctx)).toEqual([]);
    expect(agentSwitchLosses({ ...ctx, profile: "default" })).toEqual([]);
    expect(agentSwitchLosses({ ...ctx, profile: " " })).toEqual([]);
    // No change at all, whatever the row holds.
    expect(
      agentSwitchLosses({
        ...ctx,
        to: AGENT_CLAUDE,
        profile: "neo",
        pendingResume: true,
      }),
    ).toEqual([]);
  });

  it("a non-default profile is lost only on a switch to an agent without the profiles cap", () => {
    expect(agentSwitchLosses({ ...ctx, profile: "neo" })).toHaveLength(1);
    expect(agentSwitchLosses({ ...ctx, profile: "neo" })[0]).toContain('"neo"');
    // agy → Claude: Claude has profiles, and an agy row has none to lose anyway.
    expect(
      agentSwitchLosses({
        ...ctx,
        from: AGENT_AGY,
        to: AGENT_CLAUDE,
        profile: "neo",
      }),
    ).toEqual([]);
  });

  it("a pending resume is lost on ANY change (the flag is cleared either way)", () => {
    for (const [from, to] of [
      [AGENT_CLAUDE, AGENT_AGY],
      [AGENT_AGY, AGENT_CLAUDE],
    ] as const) {
      const losses = agentSwitchLosses({
        ...ctx,
        from,
        to,
        pendingResume: true,
      });
      expect(losses).toHaveLength(1);
      expect(losses[0]).toContain("continue");
    }
  });

  it("both losses are named together; the model and drive mode are never listed", () => {
    const losses = agentSwitchLosses({
      ...ctx,
      profile: "neo",
      pendingResume: true,
    });
    expect(losses).toHaveLength(2);
    expect(losses.join(" ")).not.toMatch(/model|drive mode/i);
  });

  it("the dialog names the switch and the losses; Cancel is the default and what Esc means", () => {
    const spec = agentSwitchSpec("scratch-b", AGENT_AGY, ['its profile "neo"']);
    expect(spec.title).toBe("Switch scratch-b to agy?");
    expect(spec.message).toContain('its profile "neo"');
    expect(spec.message).toContain("can't be undone");
    expect(spec.escValue).toBe("cancel");
    expect(spec.buttons.find((b) => b.variant === "primary")?.value).toBe(
      "cancel",
    );
    expect(spec.buttons.find((b) => b.value === "switch")?.variant).toBe(
      "danger",
    );
  });
});
