// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import {
  bootIpc,
  ipcCalls as calls,
  paneFor,
  settle,
  teardownIpc,
  uncaught,
} from "../components/workspace/__tests__/liveWorkspace";
import { REQUEST_EVENT, type LinkRequest } from "../companion/linkBridge";
import { resetCompanionStoreForTests } from "../companion/companionStore";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

// M21 WP4 Phase 3 — the picker's ONE selection model (operator decision Q1), on the REAL App and
// the REAL ProjectPicker: ↑/↓/⏎ in the filter box on the Mac keyboard, and the phone's
// `picker {up|down|enter|cancel}` through the real bridge, move the same highlight and open the
// same row through the row's own open path (`record_open` → a new workspace).

vi.mock(
  "../components/workspace/XtermPane",
  async () =>
    (await import("../components/workspace/__tests__/liveWorkspace"))
      .xtermPaneModule,
);
vi.mock(
  "../components/workspace/RightPanelHost",
  async () =>
    (await import("../components/workspace/__tests__/liveWorkspace"))
      .rightPanelModule,
);
vi.mock(
  "../state/useWorkflowFeaturesEnabled",
  async () =>
    (await import("../components/workspace/__tests__/liveWorkspace"))
      .gateModule,
);

const PROJECTS = [
  { display_name: "alpha", project_path: "/tmp/scratch/alpha" },
  { display_name: "bravo", project_path: "/tmp/scratch/bravo" },
  { display_name: "charlie", project_path: "/tmp/scratch/charlie" },
];

let root: Root | null = null;
let host: HTMLDivElement | null = null;
let nextReq = 1;

beforeEach(() => {
  localStorage.clear();
  resetCompanionStoreForTests();
  bootIpc((cmd) => {
    if (cmd === "list_projects") return PROJECTS;
    if (cmd === "prune_missing_projects") return [];
    if (cmd === "picker_announce_actions") return {};
    if (cmd === "companion_reply") return true;
    return null;
  });
});

afterEach(async () => {
  await teardownIpc(root, host);
  root = null;
  host = null;
  expect(uncaught).toEqual([]);
});

async function mountApp() {
  const { default: App } = await import("../App");
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<App />));
  await settle();
  await settle();
  // Positive control: the full-screen picker shows the three rows.
  expect(rowNames()).toEqual(["alpha", "bravo", "charlie"]);
}

function rowNames(): string[] {
  return [
    ...host!.querySelectorAll(
      '[data-testid="picker-recents"] .picker-recent-name',
    ),
  ].map((e) => e.textContent ?? "");
}

function highlightedName(): string | null {
  return (
    host!.querySelector(".picker-recent-row--highlighted .picker-recent-name")
      ?.textContent ?? null
  );
}

const filterBox = () =>
  host!.querySelector<HTMLInputElement>('[data-testid="picker-filter"]')!;

async function key(k: string) {
  await act(async () => {
    filterBox().dispatchEvent(
      new KeyboardEvent("keydown", { key: k, bubbles: true, cancelable: true }),
    );
  });
  await settle();
}

async function request(req: LinkRequest) {
  const reqId = nextReq++;
  await act(async () => {
    await emit(REQUEST_EVENT, { req_id: reqId, request: req });
  });
  await settle();
  const replies = calls.filter(
    (c) => c.cmd === "companion_reply" && c.args.reqId === reqId,
  );
  expect(replies).toHaveLength(1);
  return replies[0].args.result as {
    ok: boolean;
    error?: { code: string; message: string };
  };
}

const opened = () =>
  calls.filter((c) => c.cmd === "record_open").map((c) => c.args.path);

describe("the picker's selection model on the Mac keyboard", () => {
  it("starts on the first row; ↓/↑ move it, clamped at the ends", async () => {
    await mountApp();
    expect(highlightedName()).toBe("alpha");
    await key("ArrowDown");
    expect(highlightedName()).toBe("bravo");
    await key("ArrowDown");
    await key("ArrowDown");
    expect(highlightedName(), "clamped at the last row").toBe("charlie");
    await key("ArrowUp");
    expect(highlightedName()).toBe("bravo");
  });

  it("⏎ opens the highlighted row through the row's own open path", async () => {
    await mountApp();
    await key("ArrowDown");
    await key("Enter");
    await settle();
    expect(opened()).toEqual(["/tmp/scratch/bravo"]);
  });

  it("typing a filter re-highlights the first VISIBLE row", async () => {
    await mountApp();
    await key("ArrowDown");
    await key("ArrowDown");
    await act(async () => {
      const box = filterBox();
      const setter = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      )!.set!;
      setter.call(box, "ar");
      box.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
    expect(rowNames()).toEqual(["charlie"]);
    expect(highlightedName()).toBe("charlie");
  });
});

describe("the phone's picker action drives the same model", () => {
  it("down, down, enter opens the third row", async () => {
    await mountApp();
    expect(await request({ type: "picker", action: "down" })).toEqual({
      ok: true,
    });
    expect(highlightedName()).toBe("bravo");
    expect(await request({ type: "picker", action: "down" })).toEqual({
      ok: true,
    });
    expect(await request({ type: "picker", action: "enter" })).toEqual({
      ok: true,
    });
    await settle();
    expect(opened()).toEqual(["/tmp/scratch/charlie"]);
  });

  it("cancel on the full-screen picker (nothing to close) is surface_absent", async () => {
    await mountApp();
    const res = await request({ type: "picker", action: "cancel" });
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/nothing to close/);
  });

  it("with a workspace open: new_workspace opens the overlay, the phone moves in it, cancel closes it", async () => {
    await mountApp();
    const seed = (window as { __seedWorkspace?: (p: string) => void })
      .__seedWorkspace!;
    await act(async () => seed("/tmp/scratch/alpha"));
    await settle();
    expect(host!.querySelector('[data-testid="picker-overlay"]')).toBeNull();
    // No picker open now: picker actions are refused.
    expect(
      (await request({ type: "picker", action: "down" })).error?.code,
    ).toBe("surface_absent");
    expect(await request({ type: "new_workspace" })).toEqual({ ok: true });
    await settle();
    expect(
      host!.querySelector('[data-testid="picker-overlay"]'),
    ).not.toBeNull();
    expect(await request({ type: "picker", action: "down" })).toEqual({
      ok: true,
    });
    expect(highlightedName()).not.toBeNull();
    expect(await request({ type: "picker", action: "cancel" })).toEqual({
      ok: true,
    });
    await settle();
    expect(host!.querySelector('[data-testid="picker-overlay"]')).toBeNull();
  });
});

// M21 WP4 Phase 3 codify — the verify-self runner's five gaps, each written to fail if its
// property broke (not merely to pass).
describe("the picker model, codified", () => {
  async function typeFilter(text: string) {
    await act(async () => {
      const box = filterBox();
      const setter = Object.getOwnPropertyDescriptor(
        HTMLInputElement.prototype,
        "value",
      )!.set!;
      setter.call(box, text);
      box.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
  }

  it("↓, ↑ and ⏎ are consumed (preventDefault), so the filter's caret never moves", async () => {
    await mountApp();
    for (const k of ["ArrowDown", "ArrowUp", "Enter"]) {
      const ev = new KeyboardEvent("keydown", {
        key: k,
        bubbles: true,
        cancelable: true,
      });
      await act(async () => {
        filterBox().dispatchEvent(ev);
      });
      expect(ev.defaultPrevented, `${k} consumed`).toBe(true);
    }
  });

  it("a filter that keeps several rows re-highlights the FIRST one (not the clamped old index)", async () => {
    await mountApp();
    await key("ArrowDown");
    await key("ArrowDown");
    expect(highlightedName()).toBe("charlie");
    // The filter matches paths too ("/tmp/scratch/…"): "ha" keeps alpha and charlie. The old
    // index (2) would clamp to charlie; the reset lands on alpha.
    await typeFilter("ha");
    expect(rowNames()).toEqual(["alpha", "charlie"]);
    expect(highlightedName()).toBe("alpha");
  });

  it("after a filter, the phone's enter opens exactly the row highlighted on screen (one row list, M21 WP5)", async () => {
    await mountApp();
    // "ha" keeps alpha and charlie (the filter matches paths too).
    await typeFilter("ha");
    expect(rowNames()).toEqual(["alpha", "charlie"]);
    expect(await request({ type: "picker", action: "down" })).toEqual({
      ok: true,
    });
    expect(highlightedName()).toBe("charlie");
    expect(await request({ type: "picker", action: "enter" })).toEqual({
      ok: true,
    });
    await settle();
    expect(opened()).toEqual(["/tmp/scratch/charlie"]);
  });

  it("the phone's up moves the highlight back up", async () => {
    await mountApp();
    await request({ type: "picker", action: "down" });
    await request({ type: "picker", action: "down" });
    expect(highlightedName()).toBe("charlie");
    expect(await request({ type: "picker", action: "up" })).toEqual({
      ok: true,
    });
    expect(highlightedName()).toBe("bravo");
  });

  it("with nothing in the filtered list, the phone's enter is surface_absent and ⏎ opens nothing", async () => {
    await mountApp();
    await typeFilter("no-such-project");
    expect(rowNames()).toEqual([]);
    const res = await request({ type: "picker", action: "enter" });
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/no projects to pick/);
    await key("Enter");
    expect(opened()).toEqual([]);
  });

  it("⏎ makes exactly the calls a CLICK on the same row makes", async () => {
    /** Mount fresh, open bravo by `how`, return every IPC call the open made. */
    async function openBravo(how: "enter" | "click") {
      await mountApp();
      const before = calls.length;
      if (how === "enter") {
        await key("ArrowDown");
        await key("Enter");
      } else {
        const row = [
          ...host!.querySelectorAll('[data-testid="picker-recent"]'),
        ].find((b) => b.textContent?.includes("bravo")) as HTMLElement;
        await act(async () => row.click());
        await settle();
      }
      await settle();
      // The INTENT a row opens with rides into the workspace (auto-resume's fire/no-fire), not
      // into an IPC call: read it off the opened workspace's pane.
      const tileId = host!
        .querySelector('[data-testid^="filmstrip-close-"]')
        ?.getAttribute("data-testid")
        ?.replace("filmstrip-close-", "");
      const intent = tileId ? paneFor(tileId).props?.openIntent : undefined;
      const made = calls
        .slice(before)
        .filter((c) => c.cmd !== "companion_reply")
        // The workspace id is a per-launch counter (`ws-N`), so it differs between two mounts by
        // construction; everything else must match.
        .map((c) => ({
          cmd: c.cmd,
          args: {
            ...c.args,
            ...("workspaceId" in c.args ? { workspaceId: "ws-*" } : {}),
          },
        }));
      await teardownIpc(root, host);
      root = null;
      host = null;
      bootIpc((cmd) => {
        if (cmd === "list_projects") return PROJECTS;
        if (cmd === "prune_missing_projects") return [];
        if (cmd === "picker_announce_actions") return {};
        return null;
      });
      return { made, intent };
    }
    const viaEnter = await openBravo("enter");
    const viaClick = await openBravo("click");
    expect(
      viaClick.made.some((c) => c.cmd === "record_open"),
      "positive control: the click opened something",
    ).toBe(true);
    expect(viaClick.intent, "positive control: the intent is observable").toBe(
      "fire",
    );
    expect(viaEnter).toEqual(viaClick);
  });
});
