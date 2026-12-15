// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { Pip } from "../Pip";
import type { WorkspaceStatusUpdate } from "../../state/workspaceStatus";

// 2026-12-15 — the PiP mounts long after the workspaces' last events (built on the panel's first
// show; reloaded if WebKit's process dies). It used to fold only the events it saw itself, so a
// quiet workspace (a long tool call, background work, a pending question) showed grey in the PiP
// while the filmstrip showed its real color. Rendered through the REAL `Pip` with IPC mocked: the
// question is which dot the PiP's DOM shows.

const FRAME = { tiles: [{ id: "ws-a", display_name: "Alpha" }] };

let root: Root;
let host: HTMLElement;
let snapshotReply: (u: WorkspaceStatusUpdate[]) => void;
let snapshotCalls = 0;

function installIpc(snapshot: () => Promise<WorkspaceStatusUpdate[]>) {
  mockWindows("pip", "main");
  mockIPC(
    (cmd) => {
      switch (cmd) {
        case "workspace_status_snapshot":
          snapshotCalls += 1;
          return snapshot();
        case "pip_get_layout":
          return "compact";
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
}

const tick = () => new Promise((r) => setTimeout(r, 0));

async function mountPip() {
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => {
    root.render(<Pip />);
    await tick();
  });
  await act(async () => {
    await emit("pip-frame", FRAME);
    await tick();
  });
}

const dotOf = () =>
  host.querySelector('[data-testid="pip-tile-ws-a"] .status-dot')?.className;

beforeEach(() => {
  snapshotCalls = 0;
});

afterEach(() => {
  act(() => root.unmount());
  host.remove();
  clearMocks();
});

describe("the PiP folds the backend status snapshot on mount", () => {
  it("a workspace whose last event predates the PiP shows its real color, not grey", async () => {
    installIpc(async () => [
      { workspace_id: "ws-a", state: "background_work" },
    ]);
    await mountPip();
    expect(snapshotCalls).toBe(1);
    expect(dotOf()).toContain("status-dot-background");
  });

  it("a live event that lands before the snapshot reply is not overwritten by it", async () => {
    installIpc(
      () =>
        new Promise<WorkspaceStatusUpdate[]>((resolve) => {
          snapshotReply = resolve;
        }),
    );
    await mountPip();
    expect(snapshotCalls).toBe(1);
    // The Stop arrives first; the snapshot (read before it) still says running.
    await act(async () => {
      await emit("workspace-status", { workspace_id: "ws-a", state: "idle" });
      await tick();
    });
    await act(async () => {
      snapshotReply([{ workspace_id: "ws-a", state: "running" }]);
      await tick();
    });
    expect(dotOf()).toContain("status-dot-idle");
  });
});
