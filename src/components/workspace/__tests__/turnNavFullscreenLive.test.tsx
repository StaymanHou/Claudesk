// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, createRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import { createdTerminals as created, installPaneShims } from "./xtermFakes";
import { bootIpc, teardownIpc } from "./liveWorkspace";
import { WORKSPACE_STATUS_EVENT } from "../../../state/workspaceStatus";
import type { TurnNavView, XtermPaneHandle } from "../XtermPane";

// Ruling R4 (paydown-2026-12-24 WP6) — the REAL XtermPane closes turn navigation while the
// terminal shows the alternate screen. Measured live before the change: in Claude Code's
// fullscreen view a step moved the counter (2/2 → 1/2) and the viewport not at all.

vi.mock("@xterm/xterm", async () =>
  (await import("./xtermFakes")).xtermModule(),
);
vi.mock("@xterm/addon-fit", async () =>
  (await import("./xtermFakes")).fitAddonModule(),
);
vi.mock("@xterm/addon-serialize", async () =>
  (await import("./xtermFakes")).serializeAddonModule(),
);
installPaneShims();

let root: Root | null = null;
let host: HTMLDivElement | null = null;

afterEach(async () => {
  await teardownIpc(root, host);
  root = null;
  host = null;
  created.length = 0;
});

const OPEN: TurnNavView = {
  canPrev: true,
  canNext: false,
  ordinal: 2,
  total: 2,
  origin: null,
  fullscreen: false,
};
const CLOSED: TurnNavView = {
  canPrev: false,
  canNext: false,
  ordinal: 0,
  total: 0,
  origin: null,
  fullscreen: true,
};

/** A live pane with two recorded turn starts (lines 10 and 150 of a 300-line buffer). */
async function mountWithTwoTurns() {
  bootIpc((cmd) => (cmd === "cc_spawn" ? "sid-1" : null));
  const { XtermPane } = await import("../XtermPane");
  const ref = createRef<XtermPaneHandle>();
  const pushed: TurnNavView[] = [];
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => {
    root?.render(
      <XtermPane
        ref={ref}
        workspaceId="ws-1"
        projectPath="/Users/user/project"
        pendingAction={null}
        spawnCommand="cc_spawn"
        markTurnStarts
        onTurnNavChange={(nav) => pushed.push(nav)}
      />,
    );
  });
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
  const term = created[0].term;
  term.buffer.active.length = 300;
  const lines = [10, 150];
  const markers = lines.map((line, id) => ({ id, line, isDisposed: false }));
  term.registerMarker = (() =>
    markers.shift()) as unknown as typeof term.registerMarker;
  const scrolledTo: number[] = [];
  term.scrollToLine = ((n: number) =>
    scrolledTo.push(n)) as unknown as typeof term.scrollToLine;
  for (let i = 0; i < 2; i++)
    await act(async () => {
      await emit(WORKSPACE_STATUS_EVENT, {
        workspace_id: "ws-1",
        state: "running",
        is_turn_start: true,
      });
    });
  expect(pushed.at(-1)).toEqual(OPEN);
  return { pane: ref.current!, term, pushed, scrolledTo };
}

describe("turn navigation in the alternate screen", () => {
  it("entering it pushes the closed state; leaving it pushes the turns back", async () => {
    const { pane, term, pushed } = await mountWithTwoTurns();
    pushed.length = 0;
    await act(async () => term.switchBuffer("alternate"));
    expect(pushed).toEqual([CLOSED]);
    expect(pane.turnNavState()).toEqual(CLOSED);
    await act(async () => term.switchBuffer("normal"));
    expect(pushed).toEqual([CLOSED, OPEN]);
  });

  it("a step there neither scrolls nor moves the position; it works again after", async () => {
    const { pane, term, scrolledTo } = await mountWithTwoTurns();
    term.switchBuffer("alternate");
    expect(pane.stepTurn("prev")).toBe(false);
    expect(scrolledTo).toEqual([]);
    term.switchBuffer("normal");
    expect(pane.turnNavState()).toEqual(OPEN);
    expect(pane.stepTurn("prev")).toBe(true);
    expect(scrolledTo).toEqual([10]);
  });
});
