// @vitest-environment jsdom
import { AGENT_CLAUDE } from "../../state/agentCaps";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, createRef } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { EditorView } from "@codemirror/view";
import { RightPanelHost } from "../../components/workspace/RightPanelHost";
import { resetHostSubstrateStoreForTests } from "../../state/useHostSubstrate";
import {
  clearDraft,
  loadDraft,
  saveDraft,
} from "../../components/workspace/draftStore";
import { DRAFT_DEBOUNCE_MS } from "../../components/workspace/prompt/promptDraftSync";
import { PROMPT_DICTATED_WRAP_KEY } from "../../components/workspace/prompt/promptDictatedWrap";
import {
  answerRequest,
  type KeyEntry,
  type LinkReply,
  type LinkRequest,
} from "../linkBridge";
import {
  registerAppTargets,
  registerWorkspaceTargets,
  resetCompanionTargetsForTests,
} from "../companionTargets";
import {
  focusRecordFor,
  noteFocus,
  rightTabFor,
  resetCompanionStoreForTests,
} from "../companionStore";
import "../../test-support/cm6JsdomShims";
import { NOTHING_TO_SCROLL } from "../panelScroll";
import type { DocEntry } from "../../components/workspace/docsOrder";
import type {
  TerminalScrollResult,
  XtermPaneHandle,
} from "../../components/workspace/XtermPane";

// M21 WP4 Phase 2 — the phone's text, Prompt keys, send and right-panel scroll, driven through the
// REAL bridge (`answerRequest`) into the REAL RightPanelHost + PromptPanel (arch §F). What this
// pins: each request acts through the panel's own paths (a CM6 transaction → `onChange` →
// `planEdit` → `saveDraft`; the ⌘↵ `send`; ⌘⇧O's `showPanel`), on a BACKGROUND workspace
// (`visible=false`) as on the center stage, with no real focus and no rAF.
//
// The workspace's own handle (Workspace.tsx) is a stand-in here: it is driven for real in
// `linkBridgeWiring.test.tsx` and `linkBridgeTerminalLive.test.tsx`.

// Off by default; the Docs tests turn it on (the Docs tab exists only under the gate).
const gate = vi.hoisted(() => ({ on: false }));
vi.mock("../../state/useWorkflowFeaturesEnabled", () => ({
  useWorkflowFeaturesEnabled: () => gate.on,
}));

// The second terminal is stubbed (xterm cannot run in jsdom): its handle answers `scroll` with what
// the test sets, so RightPanelHost's own branch is what is under test. RightPanelHost binds
// `terminalPaneRef` to the ACTIVE pane through React's `ref`, exactly as in the app.
const terminalStub = vi.hoisted(() => ({
  result: { kind: "absent" } as { kind: string; bytes?: string },
  scrolls: [] as number[],
}));
vi.mock("../../components/workspace/TerminalPane", async () => {
  const { forwardRef, useImperativeHandle } = await import("react");
  return {
    TerminalPane: forwardRef(function TerminalPaneStub(_props, ref) {
      useImperativeHandle(ref, () => ({
        scroll: (lines: number) => {
          terminalStub.scrolls.push(lines);
          return terminalStub.result;
        },
      }));
      return null;
    }),
  };
});

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const ID = "ws-prompt";
const PATH = "/tmp/scratch/companion-prompt";
const SEED = "first thought";

let root: Root | null = null;
let host: HTMLDivElement | null = null;
const DOCS: DocEntry[] = [
  {
    rel_path: "workflow-system/product/vision.md",
    kind: "vision",
    file_name: "vision.md",
    mtime_ms: 1,
  },
];
const docs = { list: [] as DocEntry[] };
/** The stand-in terminal: only the tests that aim keys at it allow them. */
const terminalKeys = { allowed: false, got: [] as KeyEntry[] };
const returnedFocus = { count: 0 };
/** What the workspace answers; the real rule is `linkBridgeWiring.test.tsx`. */
const mayTake = { focus: true };
const injects: { sessionId: string; data: string; purpose: string }[] = [];

async function settle(ms = 30) {
  await act(async () => {
    await new Promise((r) => setTimeout(r, ms));
  });
}

async function mount({
  visible,
  center,
  terminalScroll,
}: {
  visible: boolean;
  center: boolean;
  /** What the right-panel terminal's `scroll` answers (the stubbed `TerminalPane`'s handle). */
  terminalScroll?: TerminalScrollResult;
}) {
  terminalStub.result = terminalScroll ?? { kind: "absent" };
  injects.length = 0;
  terminalKeys.got.length = 0;
  returnedFocus.count = 0;
  terminalStub.scrolls.length = 0;
  resetCompanionStoreForTests();
  resetCompanionTargetsForTests();
  saveDraft(PATH, SEED);
  mockWindows("main");
  mockIPC(
    (cmd, args) => {
      switch (cmd) {
        case "cc_inject":
          injects.push(args as (typeof injects)[number]);
          return null;
        case "fs_tree":
        case "fs_index":
        case "git_changed_files":
        case "git_recent_commits":
          return [];
        case "docs_list":
          return docs.list;
        case "docs_read":
          return "# A long document";
        case "git_file_statuses":
          return {};
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  registerWorkspaceTargets(ID, {
    focusTerminal: () => {
      returnedFocus.count += 1;
    },
    mayTakeFocus: () => mayTake.focus,
    relaunch: () => {},
    runCommand: async () => null,
    terminalKeys: async (keys) => {
      if (!terminalKeys.allowed)
        throw new Error("terminal keys must not be used with a prompt record");
      terminalKeys.got.push(...keys);
      return null;
    },
    scrollTerminal: async () => null,
  });
  registerAppTargets({
    promote: () => {},
    openPicker: () => true,
    centerStage: () => (center ? ID : null),
    openProject: () => {},
    openWorkspaces: () => [],
    rowGate: () => false,
    closeWorkspace: () => true,
  });
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () =>
    root!.render(
      <RightPanelHost
        workspaceId={ID}
        projectPath={PATH}
        visible={visible}
        workspaceProfile={null}
        workspaceAgent={AGENT_CLAUDE}
        collapsed={false}
        ccSessionId="cc-9"
        terminalPaneRef={createRef<XtermPaneHandle>()}
      />,
    ),
  );
  // The Prompt panel is `lazy()`: wait (bounded) for its CM6 view, not a fixed delay. The FIRST
  // test in a busy run meets the cold chunk import, which two fixed 30 ms waits did not cover.
  for (
    let i = 0;
    i < 100 && !host!.querySelector(".right-panel-slot--prompt .cm-editor");
    i++
  )
    await settle(20);
  // ...and one more settle for the panel's registration effect, which runs after the view exists.
  await settle();
}

afterEach(async () => {
  await act(async () => root?.unmount());
  await settle();
  host?.remove();
  root = null;
  host = null;
  resetHostSubstrateStoreForTests();
  resetCompanionTargetsForTests();
  gate.on = false;
  terminalKeys.allowed = false;
  mayTake.focus = true;
  docs.list = [];
  clearDraft(PATH);
  localStorage.removeItem(PROMPT_DICTATED_WRAP_KEY);
  clearMocks();
});

function promptView(): EditorView {
  const editor = host!.querySelector(".right-panel-slot--prompt .cm-editor");
  expect(editor, "the Prompt editor mounted").not.toBeNull();
  return EditorView.findFromDOM(editor as HTMLElement)!;
}

const promptFront = () =>
  host!
    .querySelector('[data-testid="panel-tab-prompt"]')
    ?.getAttribute("aria-selected") === "true";

async function ask(
  req: Parameters<typeof answerRequest>[0],
): Promise<LinkReply> {
  let out: LinkReply | null = null;
  await act(async () => {
    out = await answerRequest(req);
  });
  await settle();
  return out!;
}

const decoded = (b64: string) =>
  new TextDecoder().decode(Uint8Array.from(atob(b64), (c) => c.charCodeAt(0)));

describe("deliver_text", () => {
  it("into a BACKGROUND workspace: appended verbatim at the end, saved by the panel's own flush, record → prompt, never sent, tab not fronted", async () => {
    await mount({ visible: false, center: false });
    const frontBefore = promptFront();
    const text = " 然后 more words";
    expect(await ask({ type: "deliver_text", workspace_id: ID, text })).toEqual(
      { ok: true },
    );
    const view = promptView();
    expect(view.state.doc.toString()).toBe(SEED + text);
    expect(view.state.selection.main.head).toBe((SEED + text).length);
    expect(focusRecordFor(ID)).toBe("prompt");
    expect(promptFront(), "a background workspace's tab is not switched").toBe(
      frontBefore,
    );
    // The panel's own debounced write, not a direct store write: it cannot land before the
    // debounce, and is polled (bounded) after it, so a loaded machine does not fail the check.
    expect(loadDraft(PATH), "nothing written before the debounce").toBe(SEED);
    await settle(DRAFT_DEBOUNCE_MS);
    for (let i = 0; i < 40 && loadDraft(PATH) !== SEED + text; i++)
      await settle(50);
    expect(loadDraft(PATH)).toBe(SEED + text);
    expect(injects, "deliver_text never sends").toEqual([]);
  });

  it("into the CENTER STAGE: also fronts the Prompt tab (⌘⇧O's path)", async () => {
    await mount({ visible: true, center: true });
    expect(promptFront(), "positive control: not front before").toBe(false);
    expect(
      await ask({ type: "deliver_text", workspace_id: ID, text: " ok" }),
    ).toEqual({ ok: true });
    expect(promptFront()).toBe(true);
    expect(promptView().state.doc.toString()).toBe(SEED + " ok");
  });

  it("an empty text is a no-op success", async () => {
    await mount({ visible: false, center: false });
    expect(
      await ask({ type: "deliver_text", workspace_id: ID, text: "" }),
    ).toEqual({ ok: true });
    expect(promptView().state.doc.toString()).toBe(SEED);
    expect(focusRecordFor(ID), "nothing delivered, record unchanged").toBe(
      "terminal",
    );
  });
});

describe("keys with the record on the Prompt", () => {
  it("tokens insert at the caret and ⏎ is a NEWLINE, never a send", async () => {
    await mount({ visible: false, center: false });
    await ask({ type: "deliver_text", workspace_id: ID, text: "." });
    expect(
      await ask({
        type: "keys",
        workspace_id: ID,
        keys: [{ text: "A" }, { key: "enter" }, { text: "1" }],
      }),
    ).toEqual({ ok: true });
    const view = promptView();
    expect(view.state.doc.toString()).toBe(SEED + ".A\n1");
    expect(view.state.selection.main.head).toBe(view.state.doc.length);
    expect(injects).toEqual([]);
  });

  it("arrows move and backspace deletes back", async () => {
    await mount({ visible: false, center: false });
    noteFocus(ID, "prompt");
    // The caret starts at 0 in a fresh view; go to the end of the one-line seed first.
    for (let i = 0; i < SEED.length; i++)
      await ask({ type: "keys", workspace_id: ID, keys: [{ key: "right" }] });
    await ask({
      type: "keys",
      workspace_id: ID,
      keys: [{ key: "backspace" }, { key: "left" }, { text: "X" }],
    });
    expect(promptView().state.doc.toString()).toBe("first thougXh");
  });

  it("one unknown key refuses the whole call: nothing before it is applied", async () => {
    await mount({ visible: false, center: false });
    noteFocus(ID, "prompt");
    const res = await ask({
      type: "keys",
      workspace_id: ID,
      keys: [{ text: "A" }, { key: "home" }],
    });
    expect(res.ok).toBe(false);
    expect(res.error?.message).toMatch(/did not recognise/);
    expect(promptView().state.doc.toString()).toBe(SEED);
  });
});

describe("send_prompt", () => {
  it("is the ⌘↵ send: the draft goes into the session, dictated wrap honoured, the buffer clears", async () => {
    await mount({ visible: false, center: false });
    await ask({ type: "deliver_text", workspace_id: ID, text: " now" });
    expect(await ask({ type: "send_prompt", workspace_id: ID })).toEqual({
      ok: true,
    });
    expect(injects).toHaveLength(1);
    expect(injects[0].sessionId).toBe("cc-9");
    expect(injects[0].purpose).toBe("core");
    const sent = decoded(injects[0].data);
    expect(sent).toContain(SEED + " now");
    expect(sent, "the dictated wrap (default ON) is applied").not.toBe(
      SEED + " now\r",
    );
    // `@uiw/react-codemirror` holds an external `value` change back while its ~200 ms typing
    // latch (set by the delivered text's transaction) runs; the clear lands after it.
    await settle(500);
    expect(promptView().state.doc.toString()).toBe("");
  });

  it("with the dictated wrap OFF, the raw text is sent", async () => {
    localStorage.setItem(PROMPT_DICTATED_WRAP_KEY, "false");
    await mount({ visible: false, center: false });
    await ask({ type: "send_prompt", workspace_id: ID });
    expect(injects).toHaveLength(1);
    expect(decoded(injects[0].data)).toContain(SEED);
    expect(decoded(injects[0].data)).not.toContain("dictat");
  });

  it("an empty Prompt sends nothing and says so", async () => {
    saveDraft(PATH, "");
    await mount({ visible: false, center: false });
    clearDraft(PATH);
    await act(async () =>
      promptView().dispatch({
        changes: { from: 0, to: promptView().state.doc.length },
      }),
    );
    await settle();
    const res = await ask({ type: "send_prompt", workspace_id: ID });
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/empty/);
    expect(injects).toEqual([]);
  });
});

const front = () =>
  host!
    .querySelector('[role="tab"][aria-selected="true"]')
    ?.getAttribute("data-testid");
const pick = async (tab: string) => {
  await act(async () =>
    host!
      .querySelector<HTMLElement>(`[data-testid="panel-tab-${tab}"]`)!
      .click(),
  );
  expect(front(), "positive control: another tab is in front").toBe(
    `panel-tab-${tab}`,
  );
};

describe("send_prompt gives the keys back to the terminal", () => {
  it.each([
    ["the center stage", true, 1],
    ["a BACKGROUND workspace", false, 0],
  ])("a sent prompt on %s", async (_w, on, focusMoves) => {
    await mount({ visible: on, center: on });
    await ask({ type: "deliver_text", workspace_id: ID, text: " go" });
    expect(focusRecordFor(ID), "positive control").toBe("prompt");
    expect((await ask({ type: "send_prompt", workspace_id: ID })).ok).toBe(
      true,
    );
    expect(focusRecordFor(ID)).toBe("terminal");
    expect(returnedFocus.count, "real focus moves only on screen").toBe(
      focusMoves,
    );
  });

  it("a refused one moves nothing: plain keys still reach the Prompt", async () => {
    await mount({ visible: true, center: true });
    await act(async () =>
      promptView().dispatch({
        changes: { from: 0, to: promptView().state.doc.length },
      }),
    );
    await settle();
    noteFocus(ID, "prompt");
    expect((await ask({ type: "send_prompt", workspace_id: ID })).ok).toBe(
      false,
    );
    expect(focusRecordFor(ID)).toBe("prompt");
    expect(returnedFocus.count).toBe(0);
    await ask({ type: "keys", workspace_id: ID, keys: [{ text: "k" }] });
    expect(promptView().state.doc.toString()).toBe("k");
  });
});

describe("the operator is typing in the picker or a dialog", () => {
  const show: LinkRequest = {
    type: "run_command",
    workspace_id: ID,
    command: "show_prompt",
  };
  const deliver: LinkRequest = {
    type: "deliver_text",
    workspace_id: ID,
    text: " x",
  };
  const promptHasFocus = () =>
    promptView().contentDOM === document.activeElement;

  it.each([
    ["show_prompt", show],
    ["deliver_text", deliver],
  ])(
    "%s fronts the Prompt and takes no focus; the whole dictate-then-send flow leaves it there",
    async (_w, first) => {
      await mount({ visible: true, center: true });
      await pick("diff");
      const field = document.createElement("input");
      document.body.appendChild(field);
      try {
        field.focus();
        const blurs = vi.fn();
        field.addEventListener("blur", blurs);
        mayTake.focus = false;
        for (const req of [first, deliver]) {
          expect(await ask(req)).toEqual({ ok: true });
          expect(front()).toBe("panel-tab-prompt");
        }
        expect(await ask({ type: "send_prompt", workspace_id: ID })).toEqual({
          ok: true,
        });
        expect(document.activeElement).toBe(field);
        expect(
          blurs,
          "not even briefly: a blur can commit a rename",
        ).not.toHaveBeenCalled();
        expect(returnedFocus.count).toBe(0);
        expect(focusRecordFor(ID), "the phone's keys still moved").toBe(
          "terminal",
        );
      } finally {
        field.remove();
      }
    },
  );

  it("otherwise both focus the Prompt, and a quiet switch does not mute the next one", async () => {
    await mount({ visible: true, center: true });
    for (const req of [show, deliver]) {
      await pick("diff");
      // jsdom keeps focus on an editor that was just hidden; WebKit does not.
      (document.activeElement as HTMLElement | null)?.blur();
      mayTake.focus = false;
      await ask(req);
      expect(promptHasFocus(), "quiet").toBe(false);
      await pick("diff");
      mayTake.focus = true;
      await ask(req);
      expect(promptHasFocus()).toBe(true);
    }
    // ...nor a plain tab click right after one, which goes through the focus-on-front effect alone.
    await pick("diff");
    mayTake.focus = false;
    await ask(show);
    await pick("diff");
    (document.activeElement as HTMLElement).blur();
    await pick("prompt");
    expect(promptHasFocus()).toBe(true);
  });
});

describe("run_command show_prompt", () => {
  it.each([
    ["the center stage", true],
    ["a BACKGROUND workspace", false],
  ])(
    "on %s: fronts the Prompt, aims the keys at it, types and sends nothing",
    async (_w, on) => {
      await mount({ visible: on, center: on });
      await pick("diff");
      const show = () =>
        ask({ type: "run_command", workspace_id: ID, command: "show_prompt" });
      expect(await show()).toEqual({ ok: true });
      expect(front()).toBe("panel-tab-prompt");
      expect(focusRecordFor(ID)).toBe("prompt");
      expect(await show()).toEqual({ ok: true });
      expect(front(), "selects, never toggles").toBe("panel-tab-prompt");
      expect(promptView().state.doc.toString()).toBe(SEED);
      expect(injects).toEqual([]);
    },
  );

  it("the tab is in front by the time it is answered, so the phone's next keys land", async () => {
    // Outside `act`, as in the app: `act` would flush the render for us and hide a late one.
    await mount({ visible: false, center: false });
    await pick("diff");
    const g = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };
    g.IS_REACT_ACT_ENVIRONMENT = false;
    try {
      await answerRequest({
        type: "run_command",
        workspace_id: ID,
        command: "show_prompt",
      });
      expect(rightTabFor(ID)).toBe("prompt");
    } finally {
      g.IS_REACT_ACT_ENVIRONMENT = true;
    }
    await settle();
  });
});

describe("keys that name their panel", () => {
  const keys = (panel: "left" | "right" | undefined) =>
    ask({
      type: "keys",
      workspace_id: ID,
      ...(panel ? { panel } : {}),
      keys: [{ text: "k" }],
    });

  it("left reaches the terminal with the record on the Prompt, and leaves the record alone", async () => {
    terminalKeys.allowed = true;
    await mount({ visible: false, center: false });
    await pick("prompt");
    noteFocus(ID, "prompt");
    expect(await keys("left")).toEqual({ ok: true });
    expect(terminalKeys.got).toEqual([{ text: "k" }]);
    expect(promptView().state.doc.toString()).toBe(SEED);
    expect(focusRecordFor(ID)).toBe("prompt");
  });

  it("right reaches the Prompt with the record on the terminal, and leaves the record alone", async () => {
    terminalKeys.allowed = true;
    await mount({ visible: false, center: false });
    await pick("prompt");
    noteFocus(ID, "terminal");
    expect(await keys("right")).toEqual({ ok: true });
    expect(promptView().state.doc.toString()).toBe("k" + SEED);
    expect(terminalKeys.got).toEqual([]);
    expect(focusRecordFor(ID)).toBe("terminal");
    // ...and with no panel named, the record still decides.
    await keys(undefined);
    expect(terminalKeys.got).toEqual([{ text: "k" }]);
  });

  it("right behind another tab is refused and types nothing; unnamed keys still reach that Prompt", async () => {
    await mount({ visible: true, center: true });
    await pick("diff");
    noteFocus(ID, "prompt");
    const res = await keys("right");
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/not the tab in front/);
    expect(promptView().state.doc.toString()).toBe(SEED);
    expect(await keys(undefined)).toEqual({ ok: true });
    expect(promptView().state.doc.toString()).toBe("k" + SEED);
  });

  it("the store holds the tab in front, for every tab", async () => {
    gate.on = true;
    await mount({ visible: true, center: true });
    for (const tab of ["docs", "prompt", "editor", "diff", "terminal"]) {
      if (front() !== `panel-tab-${tab}`) await pick(tab);
      expect(rightTabFor(ID)).toBe(tab);
    }
  });
});

it("show_docs, too, is in front by the time it is answered", async () => {
  gate.on = true;
  await mount({ visible: false, center: false });
  await pick("prompt");
  const g = globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean };
  g.IS_REACT_ACT_ENVIRONMENT = false; // see show_prompt's own test
  try {
    await answerRequest({
      type: "run_command",
      workspace_id: ID,
      command: "show_docs",
    });
    expect(rightTabFor(ID)).toBe("docs");
  } finally {
    g.IS_REACT_ACT_ENVIRONMENT = true;
  }
  await settle();
});

describe("run_command show_docs", () => {
  const show = () =>
    ask({ type: "run_command", workspace_id: ID, command: "show_docs" });

  it.each([
    ["the center stage", true],
    ["a BACKGROUND workspace", false],
  ])(
    "on %s: fronts Docs, selects and never toggles, record unchanged",
    async (_w, on) => {
      gate.on = true;
      await mount({ visible: on, center: on });
      await pick("prompt");
      noteFocus(ID, "prompt");
      expect(await show()).toEqual({ ok: true });
      expect(front()).toBe("panel-tab-docs");
      expect(await show()).toEqual({ ok: true });
      expect(front(), "a second one keeps it in front").toBe("panel-tab-docs");
      expect(focusRecordFor(ID)).toBe("prompt");
      expect(injects, "shows a tab, sends nothing").toEqual([]);
    },
  );

  it("with workflow features off there is no Docs tab: surface_absent, and the front tab stays", async () => {
    await mount({ visible: true, center: true });
    await pick("prompt");
    const res = await show();
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/no Docs tab/);
    expect(front()).toBe("panel-tab-prompt");
  });
});

describe("scroll right", () => {
  it("a background workspace's right panel cannot scroll, and says so", async () => {
    await mount({ visible: false, center: false });
    const res = await ask({
      type: "scroll",
      workspace_id: ID,
      panel: "right",
      lines: 5,
    });
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/not on screen/);
  });

  it("on screen, a Prompt that fits its viewport moves nothing and SAYS so, never ok", async () => {
    await mount({ visible: true, center: true });
    await ask({ type: "deliver_text", workspace_id: ID, text: " x" }); // fronts the Prompt
    const scroller = promptView().scrollDOM;
    // A box, but content that fits it: setting scrollTop leaves it at 0 (jsdom clamps nothing,
    // so pin the clamp a real browser applies).
    Object.defineProperty(scroller, "clientHeight", {
      configurable: true,
      value: 200,
    });
    Object.defineProperty(scroller, "scrollTop", {
      configurable: true,
      get: () => 0,
      set: () => {},
    });
    const res = await ask({
      type: "scroll",
      workspace_id: ID,
      panel: "right",
      lines: 3,
    });
    expect(res.ok).toBe(false);
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(/Nothing to scroll/);
  });

  it("on screen, the front Prompt scrolls by its own line height", async () => {
    await mount({ visible: true, center: true });
    await ask({ type: "deliver_text", workspace_id: ID, text: " x" }); // fronts the Prompt
    const scroller = promptView().scrollDOM;
    // jsdom has no layout: give the scroller a box so the scroll is observable.
    Object.defineProperty(scroller, "clientHeight", {
      configurable: true,
      value: 200,
    });
    const before = scroller.scrollTop;
    expect(
      await ask({ type: "scroll", workspace_id: ID, panel: "right", lines: 3 }),
    ).toEqual({ ok: true });
    expect(scroller.scrollTop).toBe(
      before + 3 * promptView().defaultLineHeight,
    );
  });
});

describe("scroll right on the right-panel TERMINAL", () => {
  async function frontTerminal() {
    await act(async () => {
      document.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "t",
          metaKey: true,
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        }),
      );
    });
    await settle();
    expect(
      host!
        .querySelector('[data-testid="panel-tab-terminal"]')
        ?.getAttribute("aria-selected"),
      "positive control: the terminal tab is front",
    ).toBe("true");
  }

  it("a shell that moved answers ok, through the active terminal's own handle", async () => {
    await mount({
      visible: true,
      center: true,
      terminalScroll: { kind: "moved" },
    });
    await frontTerminal();
    expect(
      await ask({
        type: "scroll",
        workspace_id: ID,
        panel: "right",
        lines: -4,
      }),
    ).toEqual({ ok: true });
    expect(terminalStub.scrolls).toEqual([-4]);
  });

  it.each([
    [{ kind: "still" } as const, /Nothing to scroll/],
    [{ kind: "wheel", bytes: "x" } as const, /handles its own scrolling/],
    [{ kind: "refuse" } as const, /handles its own scrolling/],
  ])("%o is surface_absent, never ok, and sends nothing", async (r, words) => {
    await mount({ visible: true, center: true, terminalScroll: r });
    await frontTerminal();
    const res = await ask({
      type: "scroll",
      workspace_id: ID,
      panel: "right",
      lines: 2,
    });
    expect(res.error?.code).toBe("surface_absent");
    expect(res.error?.message).toMatch(words);
    expect(injects).toEqual([]);
  });
});

describe("scroll right on the DOCS tab", () => {
  /** A layout box jsdom does not compute, with a browser's clamp on `scrollTop`. */
  function box(el: HTMLElement, client: number, content: number) {
    let top = 0;
    Object.defineProperties(el, {
      clientHeight: { configurable: true, value: client },
      scrollHeight: { configurable: true, value: content },
      scrollTop: {
        configurable: true,
        get: () => top,
        set: (v: number) => {
          top = Math.max(0, Math.min(content - client, v));
        },
      },
    });
  }

  const scroll = (lines: number) =>
    ask({ type: "scroll", workspace_id: ID, panel: "right", lines });
  const el = (testid: string) =>
    host!.querySelector<HTMLElement>(`[data-testid="${testid}"]`);

  async function mountDocs() {
    gate.on = true;
    await mount({ visible: true, center: true });
    for (let i = 0; i < 100 && !el("docs-list"); i++) await settle(20);
    await settle();
    expect(
      el("panel-tab-docs")?.getAttribute("aria-selected"),
      "positive control: Docs is the front tab",
    ).toBe("true");
    const list = el("docs-list")!;
    box(list, 176, 900); // longer than its strip, and first in the DOM
    return list;
  }

  it("moves the document, and at its end refuses with the exact text; the list never moves", async () => {
    docs.list = DOCS;
    const list = await mountDocs();
    const content = el("docs-content")!;
    expect(content, "a document is shown").not.toBeNull();
    box(content, 400, 1000);

    expect(await scroll(20)).toEqual({ ok: true });
    expect(content.scrollTop).toBeGreaterThan(0);
    expect(await scroll(500)).toEqual({ ok: true });
    expect(content.scrollTop).toBe(600);

    const end = await scroll(20);
    expect(end.ok).toBe(false);
    expect(end.error).toEqual({
      code: "surface_absent",
      message: NOTHING_TO_SCROLL,
    });
    expect(list.scrollTop).toBe(0);
  });

  it("a document that fits is refused too, and the list still does not move", async () => {
    docs.list = DOCS;
    const list = await mountDocs();
    box(el("docs-content")!, 400, 400);
    expect((await scroll(5)).error?.message).toBe(NOTHING_TO_SCROLL);
    expect(list.scrollTop).toBe(0);
  });
});
