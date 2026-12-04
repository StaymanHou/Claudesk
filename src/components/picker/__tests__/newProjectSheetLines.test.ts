import { describe, expect, it } from "vitest";
import {
  AGENT_AGY,
  AGENT_CLAUDE,
  readAgent,
  type AgentAvailability,
} from "../../../state/agentCaps";
import { isWorkflowApplicable } from "../../../state/workflowApplicable";
import type { Profile } from "../../../state/profiles";
import {
  applySheetChange,
  freshSheetDraft,
  newProjectSheetLines,
  sheetToInitial,
  type SheetContext,
  type SheetDraft,
} from "../newProjectSheetLines";

// M20 WP2 — the new-project sheet's lines as a value (`arch/session-resumption.md` §S.3).
//
// The context's `workflowApplicable` is the REAL funnel with a local host, as the picker binds it
// (the picker passes `hostSubstrateFor(path, hostMap)`, which is `"local"` for a local path); so
// these assertions run through `isWorkflowApplicable` and `agentCaps`, not a stand-in.

const BOTH = { [AGENT_CLAUDE]: true, [AGENT_AGY]: true } as const;
const CC_ONLY = { [AGENT_CLAUDE]: true } as const;
const PROFILES: Profile[] = [
  { name: "work", config_dir: "/c/work", provenance: "created" },
  { name: "neo", config_dir: "/c/neo", provenance: "adopted" },
];

function ctx(
  gateOn: boolean,
  availability: AgentAvailability = BOTH,
): SheetContext {
  return {
    availability,
    profiles: PROFILES,
    workflowApplicable: (profile, agent) =>
      isWorkflowApplicable(gateOn, profile, "local", readAgent(agent)),
  };
}

const draft = (d: Partial<SheetDraft> = {}): SheetDraft => ({
  ...freshSheetDraft(),
  ...d,
});

describe("newProjectSheetLines", () => {
  it("a fresh draft with the gate ON and agy available has all four lines, agent first", () => {
    const lines = newProjectSheetLines(draft(), ctx(true));
    expect(lines.order).toEqual(["agent", "profile", "model", "driveMode"]);
    expect(lines.agentOptions.map((o) => o.agent)).toEqual([
      AGENT_CLAUDE,
      AGENT_AGY,
    ]);
    expect(lines.profileNames).toEqual(["work", "neo"]);
  });

  it("only Claude Code available → no agent line (exactly like a row)", () => {
    const lines = newProjectSheetLines(draft(), ctx(true, CC_ONLY));
    expect(lines.order).toEqual(["profile", "model", "driveMode"]);
    expect(lines.agentOptions).toEqual([]);
    expect(newProjectSheetLines(draft(), ctx(true, {})).order[0]).toBe(
      "profile",
    );
  });

  it("agy hides the profile, model and drive-mode lines", () => {
    const lines = newProjectSheetLines(draft({ agent: AGENT_AGY }), ctx(true));
    expect(lines.order).toEqual(["agent"]);
    expect(lines.profileNames).toEqual([]);
  });

  it("a non-default profile hides the drive-mode line", () => {
    const lines = newProjectSheetLines(draft({ profile: "work" }), ctx(true));
    expect(lines.order).toEqual(["agent", "profile", "model"]);
  });

  it("the gate OFF hides the drive-mode line (and only it)", () => {
    const lines = newProjectSheetLines(draft(), ctx(false));
    expect(lines.order).toEqual(["agent", "profile", "model"]);
  });

  it("the profile line shows even when no profile is listed (the row's rule)", () => {
    const lines = newProjectSheetLines(draft(), {
      ...ctx(true),
      profiles: [],
    });
    expect(lines.order).toContain("profile");
    expect(lines.profileNames).toEqual([]);
  });
});

describe("applySheetChange", () => {
  it("switching to agy clears profile, model and drive mode in the draft", () => {
    const d = draft({ profile: null, model: "opus", driveMode: "autopilot" });
    expect(applySheetChange(d, { agent: AGENT_AGY }, ctx(true))).toEqual({
      agent: AGENT_AGY,
      profile: null,
      model: "",
      driveMode: null,
    });
  });

  it("switching agy → Claude Code brings nothing back (the cleared values stay cleared)", () => {
    const d = applySheetChange(
      draft({ model: "opus", driveMode: "fsd" }),
      { agent: AGENT_AGY },
      ctx(true),
    );
    expect(applySheetChange(d, { agent: null }, ctx(true))).toEqual(
      freshSheetDraft(),
    );
  });

  it("picking a non-default profile clears the drive mode, keeps the model", () => {
    const d = draft({ model: "opus", driveMode: "autopilot" });
    expect(applySheetChange(d, { profile: "work" }, ctx(true))).toEqual({
      agent: null,
      profile: "work",
      model: "opus",
      driveMode: null,
    });
  });

  it("an edit that hides nothing changes only what it edits", () => {
    const d = draft({ model: "opus" });
    expect(applySheetChange(d, { driveMode: "fsd" }, ctx(true))).toEqual({
      ...d,
      driveMode: "fsd",
    });
  });
});

describe("sheetToInitial", () => {
  it("an untouched draft sends a fresh row: every field null", () => {
    const d = freshSheetDraft();
    expect(sheetToInitial(d, newProjectSheetLines(d, ctx(true)))).toEqual({
      agent: null,
      profile: null,
      model: null,
      driveMode: null,
    });
  });

  it("each shown line's value is sent, the model normalized", () => {
    const d = draft({ model: "  opus  ", driveMode: "autopilot" });
    expect(sheetToInitial(d, newProjectSheetLines(d, ctx(true)))).toEqual({
      agent: null,
      profile: null,
      model: "opus",
      driveMode: "autopilot",
    });
    const blank = draft({ model: "   " });
    expect(
      sheetToInitial(blank, newProjectSheetLines(blank, ctx(true))).model,
    ).toBeNull();
  });

  it("a hidden line is NEVER sent, even when the draft still holds a value for it", () => {
    // A draft built directly (not through `applySheetChange`) still holding values its lines
    // hide: the payload must not carry them (the backend refuses agy + a profile).
    const agy = draft({
      agent: AGENT_AGY,
      profile: "work",
      model: "opus",
      driveMode: "fsd",
    });
    expect(sheetToInitial(agy, newProjectSheetLines(agy, ctx(true)))).toEqual({
      agent: AGENT_AGY,
      profile: null,
      model: null,
      driveMode: null,
    });
    const off = draft({ driveMode: "fsd" });
    expect(
      sheetToInitial(off, newProjectSheetLines(off, ctx(false))).driveMode,
    ).toBeNull();
    const prof = draft({ profile: "work", driveMode: "fsd" });
    expect(sheetToInitial(prof, newProjectSheetLines(prof, ctx(true)))).toEqual(
      { agent: null, profile: "work", model: null, driveMode: null },
    );
  });
});
