import { afterEach, describe, expect, it, vi } from "vitest";
import { answerRequest, UNKNOWN_WORKSPACE } from "../linkBridge";
import {
  registerAppTargets,
  registerWorkspaceTargets,
  resetCompanionTargetsForTests,
} from "../companionTargets";
import { focusRecordFor, resetCompanionStoreForTests } from "../companionStore";

// M21 WP4 — `answerRequest` against fake handles: the paths a live App cannot reach on purpose
// (a handle that throws, an App not yet registered). The real handles are driven through the real
// App in `src/__tests__/linkBridgeWiring.test.tsx`.

afterEach(() => {
  resetCompanionTargetsForTests();
  resetCompanionStoreForTests();
  vi.restoreAllMocks();
});

function workspace(
  overrides: Partial<Parameters<typeof registerWorkspaceTargets>[1]> = {},
) {
  return registerWorkspaceTargets("ws-1", {
    focusTerminal: () => {},
    mayTakeFocus: () => true,
    relaunch: () => {},
    runCommand: async () => null,
    terminalKeys: async () => null,
    scrollTerminal: async () => null,
    ...overrides,
  });
}

describe("answerRequest", () => {
  it("a handle that throws answers internal in plain words, never a rejection", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => {});
    workspace({
      runCommand: async () => {
        throw new Error("boom");
      },
    });
    const res = await answerRequest({
      type: "run_command",
      workspace_id: "ws-1",
      command: "clear",
    });
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("internal");
    expect(res.error?.message).not.toContain("boom");
  });

  it("a refusal from the handle reaches the phone with its code and words", async () => {
    workspace({
      runCommand: async () => ({
        code: "surface_absent",
        message: "no button",
      }),
    });
    expect(
      await answerRequest({
        type: "run_command",
        workspace_id: "ws-1",
        command: "session_restore",
      }),
    ).toEqual({
      ok: false,
      error: { code: "surface_absent", message: "no button" },
    });
  });

  it("an unknown workspace is refused before any handle runs", async () => {
    const res = await answerRequest({
      type: "send_prompt",
      workspace_id: "ws-9",
    });
    expect(res).toEqual({
      ok: false,
      error: { code: "unknown_workspace", message: UNKNOWN_WORKSPACE },
    });
  });

  it("before App registers, focus_workspace and new_workspace answer internal, not ok", async () => {
    workspace();
    const f = await answerRequest({
      type: "focus_workspace",
      workspace_id: "ws-1",
    });
    expect(f.error?.code).toBe("internal");
    const n = await answerRequest({ type: "new_workspace" });
    expect(n.error?.code).toBe("internal");
  });

  it("focus_workspace promotes, sets the record to terminal, then focuses the terminal", async () => {
    const order: string[] = [];
    workspace({ focusTerminal: () => order.push("focus") });
    registerAppTargets({
      promote: (id) => order.push(`promote ${id}`),
      openPicker: () => true,
      centerStage: () => null,
      openProject: () => {},
      openWorkspaces: () => [],
      rowGate: () => false,
      closeWorkspace: () => true,
    });
    expect(
      await answerRequest({ type: "focus_workspace", workspace_id: "ws-1" }),
    ).toEqual({ ok: true });
    expect(order).toEqual(["promote ws-1", "focus"]);
    expect(focusRecordFor("ws-1")).toBe("terminal");
  });
});
