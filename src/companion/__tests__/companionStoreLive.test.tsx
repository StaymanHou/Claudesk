// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import {
  mountWorkspace,
  MOUNTED_ID,
  unmountWorkspace,
} from "../../components/workspace/__tests__/liveWorkspace";
import { CLEAR_TESTID } from "../../components/workspace/clearButton";
import { AGENT_AGY } from "../../state/agentCaps";
import {
  commandsFor,
  focusRecordFor,
  focusSurfaceFor,
  resetCompanionStoreForTests,
} from "../companionStore";

vi.mock(
  "../../components/workspace/XtermPane",
  async () =>
    (await import("../../components/workspace/__tests__/liveWorkspace"))
      .xtermPaneModule,
);
vi.mock(
  "../../components/workspace/RightPanelHost",
  async () =>
    (await import("../../components/workspace/__tests__/liveWorkspace"))
      .rightPanelModule,
);
vi.mock(
  "../../state/useWorkflowFeaturesEnabled",
  async () =>
    (await import("../../components/workspace/__tests__/liveWorkspace"))
      .gateModule,
);

// M21 WP3 — what a LIVE `Workspace` writes into the companion store (arch §F).
//
// ⚠️ `commands` is asserted against the buttons the SAME mount RENDERED, not against a copy of
// their conditions: the phone's keys must agree with the header (spec AC-5a, "the same funnel").

afterEach(async () => {
  await unmountWorkspace();
  resetCompanionStoreForTests();
});

/**
 * The commands the header actually shows, read from the DOM. The `show_*` ones have no header button and
 * the right half is stubbed here: `docsTabMatchesCommands.test.tsx` holds it against the real tab.
 * `remote_session` has no control on the Mac at all; its own test is below.
 */
function rendered(el: Element): string[] {
  const out: string[] = [];
  if (el.querySelector(`[data-testid="${CLEAR_TESTID}"]`)) out.push("clear");
  if (el.querySelector('[data-testid="workspace-skill-session-restore"]'))
    out.push("session_restore");
  return out;
}

describe("a workspace reports its header commands", () => {
  it.each([
    ["gate ON, default profile", { gate: true, profile: null }, 2],
    ["gate OFF", { gate: false, profile: null }, 1],
    ["gate ON, a non-default profile", { gate: true, profile: "neo" }, 1],
    [
      "gate ON, an agy workspace",
      { gate: true, profile: null, agent: AGENT_AGY },
      1,
    ],
  ] as const)("%s: commands = the rendered buttons", async (_c, opts, n) => {
    const el = await mountWorkspace(opts);
    const shown = rendered(el);
    expect(
      shown,
      "positive control: the expected number rendered",
    ).toHaveLength(n);
    expect(
      commandsFor(MOUNTED_ID).filter(
        (c) => c === "clear" || c === "session_restore",
      ),
    ).toEqual(shown);
    // The start commands go with the skill row, not with a button of their own on the phone's side.
    const row = shown.includes("session_restore");
    for (const c of ["product_vision", "session_start"] as const)
      expect(commandsFor(MOUNTED_ID).includes(c), c).toBe(row);
  });

  it.each([
    ["gate OFF (not a workflow feature)", { gate: false, profile: null }, true],
    ["a non-default profile", { gate: false, profile: "neo" }, true],
    ["agy", { gate: true, profile: null, agent: AGENT_AGY }, false],
    [
      "an SSH workspace",
      { gate: false, profile: null, projectPath: "ssh://u@host/Users/u/p" },
      false,
    ],
    [
      "no running session",
      { gate: false, profile: null, noSession: true },
      false,
    ],
  ] as const)("remote_session, %s: listed = %s", async (_c, opts, listed) => {
    await mountWorkspace(opts);
    expect(commandsFor(MOUNTED_ID).includes("remote_session")).toBe(listed);
  });

  it("drops the workspace when it closes", async () => {
    await mountWorkspace({ gate: true, profile: null });
    expect(commandsFor(MOUNTED_ID)).not.toEqual([]);
    await unmountWorkspace();
    expect(commandsFor(MOUNTED_ID)).toEqual([]);
  });
});

describe("the focus record follows real focus inside the workspace", () => {
  async function focusIn(target: Element) {
    await act(async () => {
      target.dispatchEvent(new FocusEvent("focusin", { bubbles: true }));
    });
  }

  it("defaults to terminal; Prompt → prompt; editor → other (record kept); terminal → terminal", async () => {
    const el = await mountWorkspace({ gate: false, profile: null });
    expect(focusRecordFor(MOUNTED_ID)).toBe("terminal");

    // The real right half is RightPanelHost's root (stubbed here): stand one in, inside the
    // workspace root, where the capture-phase focusin listener sees it.
    const right = document.createElement("div");
    right.className = "workspace-right";
    el.querySelector(`[data-testid="workspace-${MOUNTED_ID}"]`)!.appendChild(
      right,
    );
    const prompt = document.createElement("div");
    prompt.className = "prompt-panel";
    // The real Prompt editor is CM6, whose root is `.cm-editor`.
    const cm = document.createElement("div");
    cm.className = "cm-editor";
    const toolbarButton = document.createElement("button");
    prompt.append(toolbarButton, cm);
    right.appendChild(prompt);
    // A Prompt-panel BUTTON is not the editor: "other", and the record stays terminal (WP4 must
    // not send keys into CM6 because a toolbar button had focus).
    await focusIn(toolbarButton);
    expect(focusSurfaceFor(MOUNTED_ID)).toBe("other");
    expect(focusRecordFor(MOUNTED_ID)).toBe("terminal");
    await focusIn(cm);
    expect(focusRecordFor(MOUNTED_ID)).toBe("prompt");
    expect(focusSurfaceFor(MOUNTED_ID)).toBe("prompt");

    const editor = document.createElement("div");
    right.appendChild(editor);
    await focusIn(editor);
    expect(focusSurfaceFor(MOUNTED_ID)).toBe("other");
    expect(
      focusRecordFor(MOUNTED_ID),
      "the record keeps the last key surface",
    ).toBe("prompt");

    await focusIn(el.querySelector(".workspace-left")!);
    expect(focusRecordFor(MOUNTED_ID)).toBe("terminal");
    expect(focusSurfaceFor(MOUNTED_ID)).toBe("terminal");
  });
});
