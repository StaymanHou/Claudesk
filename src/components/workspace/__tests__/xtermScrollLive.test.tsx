// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, createRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { createdTerminals as created, installPaneShims } from "./xtermFakes";
import { bootIpc, ipcCalls, teardownIpc } from "./liveWorkspace";
import type { XtermPaneHandle } from "../XtermPane";

// M21 WP4 Phase 2 — the REAL XtermPane's `scroll` handle (the companion link's left scroll). The
// live harness stubs the pane, so this is where its own logic is pinned: the plan is read from the
// real terminal's buffer type, mouse mode and (private) mouse encoding; the viewport branch answers
// `moved` only when `viewportY` changed; and the pane NEVER writes to the PTY itself (wheel bytes
// are RETURNED for the caller's injection funnel).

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

async function mount() {
  bootIpc((cmd) => (cmd === "cc_spawn" ? "sid-1" : null));
  const { XtermPane } = await import("../XtermPane");
  const ref = createRef<XtermPaneHandle>();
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
      />,
    );
  });
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
  expect(created).toHaveLength(1);
  return { pane: ref.current!, term: created[0].term };
}

const ptyWrites = () =>
  ipcCalls.filter((c) => c.cmd === "cc_input" || c.cmd === "cc_inject");

describe("the real pane's companion scroll", () => {
  it("a shell (normal buffer) scrolls xterm's viewport and says whether it moved", async () => {
    const { pane, term } = await mount();
    term.buffer.active.baseY = 100;
    term.buffer.active.viewportY = 100;
    expect(pane.scroll(-20)).toEqual({ kind: "moved" });
    expect(term.scrolled).toEqual([-20]);
    expect(term.buffer.active.viewportY).toBe(80);
    // At the top already: nothing moves, and it says so.
    term.buffer.active.viewportY = 0;
    expect(pane.scroll(-5)).toEqual({ kind: "still" });
    expect(ptyWrites()).toEqual([]);
  });

  it("an alternate-screen TUI with SGR mouse tracking (Claude Code): the wheel bytes are RETURNED, nothing written, the viewport untouched", async () => {
    const { pane, term } = await mount();
    term.buffer.active.type = "alternate";
    term.modes.mouseTrackingMode = "any";
    term._core.coreMouseService.activeEncoding = "SGR";
    expect(pane.scroll(-2)).toEqual({
      kind: "wheel",
      bytes: "\x1b[<64;40;12M\x1b[<64;40;12M",
    });
    expect(term.scrolled).toEqual([]);
    expect(ptyWrites()).toEqual([]);
  });

  it("an alternate screen without mouse tracking is refused (never arrow keys)", async () => {
    const { pane, term } = await mount();
    term.buffer.active.type = "alternate";
    expect(pane.scroll(3)).toEqual({ kind: "refuse" });
    expect(ptyWrites()).toEqual([]);
  });
});
