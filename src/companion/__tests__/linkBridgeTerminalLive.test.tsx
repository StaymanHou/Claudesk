// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import {
  ipcCalls,
  mountWorkspace,
  MOUNTED_ID,
  unmountWorkspace,
} from "../../components/workspace/__tests__/liveWorkspace";
import { AGENT_AGY } from "../../state/agentCaps";
import { encodeBase64 } from "../../cc/bridge";
import { answerRequest, type LinkReply } from "../linkBridge";
import { resetCompanionTargetsForTests } from "../companionTargets";
import { commandsFor, resetCompanionStoreForTests } from "../companionStore";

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

// M21 WP4 Phase 2 — `keys` with the record on the terminal, on a REAL `Workspace` whose agent or
// host differs from the default: an agy workspace (basic tier, no workflow cap) and a remote one.
// Both must write the keys through the same funnel (`cc_inject`, purpose `core`): keys are stock
// input every agent accepts, and the backend prepares a remote pane itself.

afterEach(async () => {
  await unmountWorkspace();
  resetCompanionTargetsForTests();
  resetCompanionStoreForTests();
});

async function ask(
  req: Parameters<typeof answerRequest>[0],
): Promise<LinkReply> {
  let out: LinkReply | null = null;
  await act(async () => {
    out = await answerRequest(req);
  });
  return out!;
}

const KEYS = [{ key: "down" }, { key: "enter" }] as const;

describe("terminal keys on other agents and hosts", () => {
  it("an agy workspace: keys go in as core (its caps gate refuses only workflow)", async () => {
    await mountWorkspace({ gate: true, profile: null, agent: AGENT_AGY });
    // Positive control on the workspace's own report: agy has clear but no restore.
    expect(commandsFor(MOUNTED_ID)).toEqual(["clear", "show_prompt"]);
    expect(
      await ask({ type: "keys", workspace_id: MOUNTED_ID, keys: [...KEYS] }),
    ).toEqual({ ok: true });
    expect(
      ipcCalls.filter((c) => c.cmd === "cc_inject").map((c) => c.args),
    ).toEqual([
      { sessionId: "cc-1", data: encodeBase64("\x1b[B\r"), purpose: "core" },
    ]);
  });

  it("a remote workspace: the same cc_inject path (the backend prepares the pane)", async () => {
    await mountWorkspace({
      gate: false,
      profile: null,
      projectPath: "ssh://me@mini-host/Users/me/remote-proj",
    });
    expect(
      await ask({ type: "keys", workspace_id: MOUNTED_ID, keys: [...KEYS] }),
    ).toEqual({ ok: true });
    expect(
      ipcCalls.filter((c) => c.cmd === "cc_inject").map((c) => c.args),
    ).toEqual([
      { sessionId: "cc-1", data: encodeBase64("\x1b[B\r"), purpose: "core" },
    ]);
    expect(ipcCalls.filter((c) => c.cmd === "cc_input")).toEqual([]);
  });

  it("a refused injection (a remote pane that never got ready) answers with its reason, never ok", async () => {
    await mountWorkspace({
      gate: false,
      profile: null,
      projectPath: "ssh://me@mini-host/Users/me/remote-proj",
      ipcRejects: { cc_inject: "the remote pane never became ready" },
    });
    vi.spyOn(console, "warn").mockImplementation(() => {});
    const res = await ask({
      type: "keys",
      workspace_id: MOUNTED_ID,
      keys: [...KEYS],
    });
    expect(res.ok).toBe(false);
    expect(res.error?.message).toContain("the remote pane never became ready");
  });
});
