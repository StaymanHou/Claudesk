// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { renderToStaticMarkup } from "react-dom/server";
import { JSDOM } from "jsdom";
import {
  mountWorkspace,
  rightPanel,
  uncaught,
  unmountWorkspace,
} from "./liveWorkspace";
import {
  AGENT_AGY,
  AGENT_CLAUDE,
  agentCaps,
  type Agent,
} from "../../../state/agentCaps";
import { isWorkflowApplicable } from "../../../state/workflowApplicable";
import { workspaceSurfaces } from "../../../state/workspaceSurfaces";
import { cellLines } from "../../../cc/driveMode";
import { showSkillButtons } from "../skillButtons";
import { showRecycleButton } from "../recycleButton";

vi.mock(
  "../XtermPane",
  async () => (await import("./liveWorkspace")).xtermPaneModule,
);
vi.mock(
  "../RightPanelHost",
  async () => (await import("./liveWorkspace")).rightPanelModule,
);
vi.mock(
  "../../../state/useWorkflowFeaturesEnabled",
  async () => (await import("./liveWorkspace")).gateModule,
);

// M19 WP4 — the `agentTierGuard` (`workflow-system/product/arch/agent-clis.md` §F).
//
// COMPLEMENTARY to the OFF-invariant guard, and the opposite gate: the workflow gate is ON, the
// profile is the default one, the workspace is LOCAL, and the only variable is the AGENT. A
// basic-tier agent (`agy`) must get no workflow surface and no CC-tier surface, through the two
// funnels that took the agent as an input (`isWorkflowApplicable`'s fourth, `workspaceSurfaces`'
// second), never through a per-site check.
//
// Two instruments (docs/lessons/source-text-guards.md: render a DOM question, guard only a source
// question):
//   - the PURE subjects: each derivation the surfaces render from, fed by the funnels;
//   - the LIVE subjects: a real `Workspace` mount and a real `ProjectModelCell` render, so the
//     answer is the DOM, not a predicate a caller might ignore.
// Every "absent" is paired with the same query on a Claude Code mount (the positive control): an
// absent element proves nothing if it would be absent anyway.
//
// ⚠️ M19 owns NO arm of the OFF-invariant guard (6 arms; 11 subjects at M19, 12 since M20 WP2 added one to arm 4). This is a
// separate guard, and the last block below pins that it did not leak into the other one.
//
// Mutation-proof (each subject alone, a `Tests N` line per run, at WP4 Phase 1 build): flip
// `AGY_CAPS.workflow`; pass `true` for `modelOverride` in `ProjectModelCell`; set `AGY.supervisor`
// / `AGY.turnJump` true; drop the agent from `isWorkflowApplicable`'s AND. Each fails its own
// subject here.

const LOCAL = "/tmp/scratch/scratch-a";
const ON = true;
const DEFAULT_PROFILE_REF = null;

/** The workflow funnel as a LOCAL default-profile workspace with the gate ON reads it. */
const applicable = (agent: Agent) =>
  isWorkflowApplicable(ON, DEFAULT_PROFILE_REF, "local", agent);

describe("agentTierGuard — the pure subjects (gate ON, default profile, local)", () => {
  it("the workflow funnel is closed for agy, open for Claude (positive control)", () => {
    expect(applicable(AGENT_AGY)).toBe(false);
    expect(applicable(AGENT_CLAUDE)).toBe(true);
  });

  it("the picker cell's lines: no model and no drive-mode line for agy", () => {
    const lines = (agent: Agent) =>
      cellLines(
        "opus",
        "autopilot",
        applicable(agent),
        "Default",
        agentCaps(agent).modelOverride,
      ).map((l) => l.kind);
    expect(lines(AGENT_AGY)).toEqual([]);
    expect(lines(AGENT_CLAUDE)).toEqual(["model", "driveMode"]);
  });

  it("the skill row and Recycle do not exist for agy", () => {
    const inputs = (agent: Agent) => ({
      workflowEnabled: applicable(agent),
      ccSessionId: "cc-1",
    });
    expect(showSkillButtons(inputs(AGENT_AGY))).toBe(false);
    expect(showRecycleButton(inputs(AGENT_AGY))).toBe(false);
    expect(showSkillButtons(inputs(AGENT_CLAUDE))).toBe(true);
    expect(showRecycleButton(inputs(AGENT_CLAUDE))).toBe(true);
  });

  it("the kind funnel: no supervisor and no turn jump for agy, the IDE half kept", () => {
    const agy = workspaceSurfaces(LOCAL, AGENT_AGY);
    expect(agy.supervisor).toBe(false);
    expect(agy.turnJump).toBe(false);
    for (const k of [
      "editor",
      "diff",
      "terminal",
      "fileTree",
      "fsWatch",
    ] as const)
      expect(agy[k], k).toBe(true);
    const claude = workspaceSurfaces(LOCAL, AGENT_CLAUDE);
    expect(claude.supervisor).toBe(true);
    expect(claude.turnJump).toBe(true);
  });
});

// The live Workspace: each surface by its own testid.
const WORKFLOW_AND_CC_TIER = [
  "workspace-skill-row",
  "workspace-header-drivemode",
  "workspace-header-supervisor",
  "workspace-turn-prev",
  "workspace-turn-next",
] as const;

afterEach(async () => {
  await unmountWorkspace();
});

describe("agentTierGuard — a LIVE Workspace mount (gate ON, default profile)", () => {
  it("Claude Code: every workflow and CC-tier surface is present (positive control)", async () => {
    const el = await mountWorkspace({
      gate: true,
      storedDriveMode: "autopilot",
      profile: null,
      agent: AGENT_CLAUDE,
    });
    for (const id of WORKFLOW_AND_CC_TIER)
      expect(el.querySelector(`[data-testid="${id}"]`), id).not.toBeNull();
    expect(
      el.querySelector('[data-testid="workspace-recycle"]'),
    ).not.toBeNull();
    expect(uncaught).toEqual([]);
  });

  it("agy: every workflow and CC-tier surface is absent, and Recycle too", async () => {
    const el = await mountWorkspace({
      gate: true,
      storedDriveMode: "autopilot",
      profile: null,
      agent: AGENT_AGY,
    });
    for (const id of WORKFLOW_AND_CC_TIER)
      expect(el.querySelector(`[data-testid="${id}"]`), id).toBeNull();
    expect(el.querySelector('[data-testid="workspace-recycle"]')).toBeNull();
    expect(uncaught).toEqual([]);
  });

  it("the right panel receives THIS workspace's agent (its funnels read it)", async () => {
    await mountWorkspace({ gate: true, profile: null, agent: AGENT_AGY });
    expect(rightPanel.props?.workspaceAgent).toBe(AGENT_AGY);
  });
});

// The live picker cell (a real render; the gate mocked ON through the same seam module).
describe("agentTierGuard — the picker row cell (gate ON)", () => {
  async function renderCell(agent: string | null) {
    const { ProjectModelCell } = await import("../../picker/ProjectModelCell");
    const html = renderToStaticMarkup(
      <ProjectModelCell
        projectPath="/tmp/proj"
        projectLabel="proj"
        seedModel="opus"
        seedDriveMode="autopilot"
        profile={null}
        agent={agent}
      />,
    );
    return new JSDOM(`<!doctype html><body>${html}</body>`).window.document;
  }
  const LINES = [
    "project-profile-line",
    "picker-recent-model-line",
    "picker-recent-mode-line",
  ] as const;

  it("a Claude Code row has the profile, model and drive-mode lines (positive control)", async () => {
    const { gate } = await import("./liveWorkspace");
    gate.enabled = true;
    const doc = await renderCell(null);
    for (const id of LINES)
      expect(doc.querySelector(`[data-testid="${id}"]`), id).not.toBeNull();
  });

  it("an agy row has none of them", async () => {
    const { gate } = await import("./liveWorkspace");
    gate.enabled = true;
    const doc = await renderCell(AGENT_AGY);
    for (const id of LINES)
      expect(doc.querySelector(`[data-testid="${id}"]`), id).toBeNull();
    expect(doc.body.textContent).not.toContain("opus");
    expect(doc.body.textContent).not.toContain("autopilot");
  });
});

// M19 owns no arm of the OFF-invariant guard: its pinned subject list was 11 across 6 arms.
// M20 WP2 added ONE subject to arm 4 (the new-project sheet's lines), making 12, still 6 arms:
// this pin moves with that deliberate change and still fails on any OTHER addition (an M19-style
// agent surface sneaking in as a subject) or a seventh arm.
describe("agentTierGuard — the OFF-invariant guard's shape is unchanged", () => {
  it("still 6 arms / 12 subjects", () => {
    const src = readFileSync(
      join(
        __dirname,
        "..",
        "..",
        "..",
        "state",
        "__tests__",
        "offInvariantGuard.test.ts",
      ),
      "utf8",
    );
    const start = src.indexOf("still polices all six registries");
    const end = src.indexOf("];", start);
    expect(start).toBeGreaterThan(-1);
    const block = src.slice(start, end);
    const subjects = [...block.matchAll(/"(\d) [A-Z][^"]*"/g)];
    expect(subjects).toHaveLength(12);
    expect(new Set(subjects.map((m) => m[1]))).toEqual(
      new Set(["1", "2", "3", "4", "5", "6"]),
    );
  });
});
