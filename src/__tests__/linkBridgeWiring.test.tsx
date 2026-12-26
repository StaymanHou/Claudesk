// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { emit } from "@tauri-apps/api/event";
import {
  bootIpc,
  gate,
  ipcCalls as calls,
  paneFor,
  settle,
  teardownIpc,
  uncaught,
} from "../components/workspace/__tests__/liveWorkspace";
import {
  registerPanelTargets,
  type PanelTargets,
} from "../companion/companionTargets";
import { REQUEST_EVENT, type LinkRequest } from "../companion/linkBridge";
import {
  focusRecordFor,
  noteFocus,
  resetCompanionStoreForTests,
} from "../companion/companionStore";
import { encodeBase64 } from "../cc/bridge";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

// M21 WP4 Phase 1 — the phone's commands, driven through the REAL `App` and REAL `Workspace`s
// (arch §F). A request arrives exactly as Rust sends it, a `companion-request` event; the answer
// is the `companion_reply` invoke the bridge makes. What this file pins and the bridge's unit
// tests cannot: that App mounts the bridge, that App and every Workspace REGISTER their handles,
// and that each handle calls the function its Claudesk control calls (⌘⇧digit's promotion, the
// header buttons' `fireSkill`, ⌘⇧N's overlay), on the center stage AND on a background workspace.
//
// Stubbed, and nothing else: `XtermPane`, `RightPanelHost` and the gate seam (`liveWorkspace`).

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

const A = "/tmp/scratch/scratch-a";
const B = "/tmp/scratch/scratch-b"; // opened second, so it is center stage

let ids: Record<"a" | "b", string> = { a: "", b: "" };
let root: Root | null = null;
let host: HTMLDivElement | null = null;
let nextReq = 1;
/** What Rust answers `companion_remote_session` (null = accepted). */
let remoteSessionAnswer: () => unknown = () => null;

beforeEach(() => {
  localStorage.clear();
  resetCompanionStoreForTests();
  gate.enabled = false;
  remoteSessionAnswer = () => null;
  bootIpc((cmd) => {
    if (cmd === "list_projects" || cmd === "prune_missing_projects") return [];
    if (cmd === "picker_announce_actions") return {};
    if (cmd === "companion_reply") return true;
    if (cmd === "companion_remote_session") return remoteSessionAnswer();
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
}

/** Mount the real App and open A then B through the seed seam; give each a CC session. */
async function mountWithTwo() {
  await mountApp();
  const seed = (window as { __seedWorkspace?: (p: string) => void })
    .__seedWorkspace!;
  await act(async () => seed(A));
  await act(async () => seed(B));
  await settle();
  ids = { a: idOf("scratch-a"), b: idOf("scratch-b") };
  for (const [k, sid] of [
    ["a", "cc-a"],
    ["b", "cc-b"],
  ] as const) {
    const cb = paneFor(ids[k]).props?.onSessionId;
    if (!cb) throw new Error("Workspace passed no onSessionId to the pane");
    await act(async () => cb(sid));
  }
  await settle();
  // Positive control: B is center stage, A is in the background.
  expect(focusedId()).toBe(ids.b);
}

function idOf(name: string): string {
  const el = host!.querySelector(`[aria-label="Close ${name}"]`);
  const id = el?.getAttribute("data-testid")?.replace("filmstrip-close-", "");
  if (!id) throw new Error(`no open workspace named ${name}`);
  return id;
}

function focusedId(): string | null {
  const cur = host!.querySelector('.filmstrip [aria-current="true"]');
  const close = cur?.querySelector('[data-testid^="filmstrip-close-"]');
  return (
    close?.getAttribute("data-testid")?.replace("filmstrip-close-", "") ?? null
  );
}

/** Send one request as Rust does and return the bridge's `companion_reply` result. */
async function request(req: LinkRequest) {
  const reqId = nextReq++;
  await act(async () => {
    await emit(REQUEST_EVENT, { req_id: reqId, request: req });
  });
  await settle();
  const replies = calls.filter(
    (c) => c.cmd === "companion_reply" && c.args.reqId === reqId,
  );
  expect(replies, `exactly one reply for request ${reqId}`).toHaveLength(1);
  return replies[0].args.result as {
    ok: boolean;
    error?: { code: string; message: string };
  };
}

const injects = () => calls.filter((c) => c.cmd === "cc_inject");

describe("the companion bridge on the real App", () => {
  it("is mounted and App's handles are registered: new_workspace opens the ⌘⇧N overlay", async () => {
    await mountWithTwo();
    expect(host!.querySelector('[data-testid="picker-overlay"]')).toBeNull();
    expect(await request({ type: "new_workspace" })).toEqual({ ok: true });
    expect(
      host!.querySelector('[data-testid="picker-overlay"]'),
    ).not.toBeNull();
  });

  it("new_workspace with no workspace open succeeds and opens nothing (the picker is the window)", async () => {
    await mountApp();
    expect(await request({ type: "new_workspace" })).toEqual({ ok: true });
    expect(host!.querySelector('[data-testid="picker-overlay"]')).toBeNull();
  });

  it("focus_workspace promotes a background workspace and points its keys at the terminal", async () => {
    await mountWithTwo();
    noteFocus(ids.a, "prompt");
    expect(
      await request({ type: "focus_workspace", workspace_id: ids.a }),
    ).toEqual({
      ok: true,
    });
    expect(focusedId()).toBe(ids.a);
    expect(focusRecordFor(ids.a)).toBe("terminal");
  });

  it.each(["a", "b"] as const)(
    "run_command clear on %s (b = center stage, a = background) sends /clear through the button's path",
    async (which) => {
      await mountWithTwo();
      expect(
        await request({
          type: "run_command",
          workspace_id: ids[which],
          command: "clear",
        }),
      ).toEqual({ ok: true });
      expect(injects().map((c) => c.args)).toEqual([
        {
          sessionId: which === "a" ? "cc-a" : "cc-b",
          data: encodeBase64("/clear\r"),
          purpose: "core",
        },
      ]);
      expect(focusedId(), "a command never promotes").toBe(ids.b);
    },
  );

  it("remote_session goes to Rust with THAT workspace's session; the webview types nothing", async () => {
    await mountWithTwo();
    const req = {
      type: "run_command",
      workspace_id: ids.a,
      command: "remote_session",
    } as const;
    expect(await request(req)).toEqual({ ok: true });
    expect(
      calls
        .filter((c) => c.cmd === "companion_remote_session")
        .map((c) => c.args),
    ).toEqual([{ workspaceId: ids.a, sessionId: "cc-a", projectPath: A }]);
    expect(injects()).toEqual([]);
    expect(focusedId(), "a command never promotes").toBe(ids.b);

    // Rust's refusal reaches the phone as it is; a rejection is `internal`, never silence.
    const refusal = { code: "waiting_for_answer", message: "a question" };
    remoteSessionAnswer = () => refusal;
    expect(await request(req)).toEqual({ ok: false, error: refusal });
    remoteSessionAnswer = () => {
      throw new Error("no such session");
    };
    expect((await request(req)).error?.code).toBe("internal");
  });

  it("restore with the gate OFF (no restore button) is surface_absent and sends nothing", async () => {
    await mountWithTwo();
    const res = await request({
      type: "run_command",
      workspace_id: ids.a,
      command: "session_restore",
    });
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/no restore button/);
    expect(injects()).toEqual([]);
  });

  it("restore with the gate ON sends /session-restore as a workflow injection", async () => {
    gate.enabled = true;
    await mountWithTwo();
    expect(
      await request({
        type: "run_command",
        workspace_id: ids.a,
        command: "session_restore",
      }),
    ).toEqual({ ok: true });
    expect(injects().map((c) => c.args)).toEqual([
      {
        sessionId: "cc-a",
        data: encodeBase64("/session-restore\r"),
        purpose: "workflow",
      },
    ]);
  });

  it.each(["a", "b"] as const)(
    "keys with the record on the terminal (%s) go to THAT session as the exact VT bytes, purpose core",
    async (which) => {
      await mountWithTwo();
      expect(
        await request({
          type: "keys",
          workspace_id: ids[which],
          keys: [
            { key: "up" },
            { key: "down" },
            { key: "enter" },
            { text: "1" },
          ],
        }),
      ).toEqual({ ok: true });
      expect(injects().map((c) => c.args)).toEqual([
        {
          sessionId: which === "a" ? "cc-a" : "cc-b",
          data: encodeBase64("\x1b[A\x1b[B\r1"),
          purpose: "core",
        },
      ]);
      expect(calls.filter((c) => c.cmd === "cc_input")).toEqual([]);
    },
  );

  it("a sent prompt focuses the center stage's terminal, but never takes the keyboard from the picker or a dialog", async () => {
    await mountWithTwo();
    // The right half is stubbed here; its real send is `linkBridgePromptLive.test.tsx`.
    const off = registerPanelTargets(ids.b, {
      sendPrompt: async () => null,
    } as unknown as PanelTargets);
    const send = () => request({ type: "send_prompt", workspace_id: ids.b });
    const focuses = () => paneFor(ids.b).focuses;
    const inside = document.createElement("div");
    inside.innerHTML =
      '<textarea id="t-editor"></textarea><div role="dialog"><input id="t-dialog" /></div>';
    host!
      .querySelector(`[data-testid="workspace-${ids.b}"]`)!
      .appendChild(inside);
    const from = async (el: HTMLElement | null) => {
      await act(async () => {
        if (el) el.focus();
        else (document.activeElement as HTMLElement | null)?.blur();
      });
      const before = focuses();
      expect(await send()).toEqual({ ok: true });
      return focuses() - before;
    };
    expect(await from(null), "nothing focused").toBe(1);
    expect(
      await from(inside.querySelector<HTMLElement>("#t-editor")),
      "typing in the same workspace",
    ).toBe(1);
    expect(
      await from(inside.querySelector<HTMLElement>("#t-dialog")),
      "a dialog in the workspace (finder, search)",
    ).toBe(0);
    const outside = document.createElement("input"); // e.g. renaming a filmstrip tile
    host!.appendChild(outside);
    expect(await from(outside), "a field outside the workspace").toBe(0);
    await request({ type: "new_workspace" });
    const filter = host!.querySelector<HTMLElement>(
      '[data-testid="picker-overlay"] input',
    )!;
    expect(await from(filter), "the open picker").toBe(0);
    expect(document.activeElement).toBe(filter);
    off();
  });

  it("scroll left moves THAT workspace's CC terminal through its own scrollLines", async () => {
    await mountWithTwo();
    expect(
      await request({
        type: "scroll",
        workspace_id: ids.a,
        panel: "left",
        lines: -20,
      }),
    ).toEqual({ ok: true });
    expect(paneFor(ids.a).scrolls).toEqual([-20]);
    expect(paneFor(ids.b).scrolls).toEqual([]);
  });

  it("scroll left on a CC pane (alternate screen, mouse tracking) writes the WHEEL ticks through the funnel", async () => {
    await mountWithTwo();
    paneFor(ids.a).scrollResult = {
      kind: "wheel",
      bytes: "\x1b[<64;5;5M".repeat(3),
    };
    expect(
      await request({
        type: "scroll",
        workspace_id: ids.a,
        panel: "left",
        lines: -3,
      }),
    ).toEqual({ ok: true });
    expect(injects().map((c) => c.args)).toEqual([
      {
        sessionId: "cc-a",
        data: encodeBase64("\x1b[<64;5;5M".repeat(3)),
        purpose: "core",
      },
    ]);
  });

  it.each([
    ["still", /Nothing to scroll/],
    ["refuse", /does not take scrolling/],
  ] as const)(
    "scroll left that moves nothing (%s) is surface_absent, never ok, and sends nothing",
    async (kind, words) => {
      await mountWithTwo();
      paneFor(ids.a).scrollResult = { kind };
      const res = await request({
        type: "scroll",
        workspace_id: ids.a,
        panel: "left",
        lines: 10,
      });
      expect(res.error?.code).toBe("surface_absent");
      expect(res.error?.message).toMatch(words);
      expect(injects()).toEqual([]);
    },
  );

  it("a right-half request before the Prompt panel registered says it is loading, never ok", async () => {
    // `RightPanelHost` is stubbed in this file, so no panel handle ever registers: the state a
    // request meets while the lazy Prompt chunk is still loading.
    await mountWithTwo();
    const res = await request({
      type: "deliver_text",
      workspace_id: ids.a,
      text: "hello",
    });
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/still loading/);
  });

  it("an id that is not open is unknown_workspace, and so is a workspace after it closes", async () => {
    await mountWithTwo();
    const res = await request({
      type: "focus_workspace",
      workspace_id: "ws-999",
    });
    expect(res.error?.code).toBe("unknown_workspace");
    await act(async () => {
      (
        host!.querySelector(
          `[data-testid="filmstrip-close-${ids.a}"]`,
        ) as HTMLElement
      ).click();
    });
    await settle();
    const after = await request({
      type: "run_command",
      workspace_id: ids.a,
      command: "clear",
    });
    expect(after.error?.code).toBe("unknown_workspace");
    expect(injects()).toEqual([]);
  });
});
