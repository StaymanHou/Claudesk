// @vitest-environment jsdom
import { AGENT_CLAUDE } from "../../../state/agentCaps";
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { EditorView } from "@codemirror/view";
import { RightPanelHost } from "../RightPanelHost";
import { resetHostSubstrateStoreForTests } from "../../../state/useHostSubstrate";
import { saveDraft, clearDraft } from "../draftStore";
import "../../../test-support/cm6JsdomShims";

// Companion inbox 2026-12-15 — ⌘⇧O ALWAYS leaves the keyboard focus in the Prompt editor, caret at
// the END of the draft, including when the Prompt panel is ALREADY front (the case that used to
// do nothing: `autoFocus` only fires on a false → true change).
//
// The REAL RightPanelHost + the REAL PromptPanel. A stand-in "CC pane" textarea OUTSIDE the right
// panel holds the focus before each chord, as it does right after an agent key.
//
// ⚠️ The draft is seeded NON-EMPTY so "caret at the end" discriminates: CM6 starts its selection
// at 0, so an empty draft would pass the caret check with the caret-move deleted.

vi.mock("../../../state/useWorkflowFeaturesEnabled", () => ({
  useWorkflowFeaturesEnabled: () => false,
}));

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const REMOTE = "ssh://me@mini-host/Users/me/focus-proj";
const LOCAL = "/tmp/scratch/prompt-focus-local";
const DRAFT = "half a dictated thought";

let root: Root | null = null;
let host: HTMLDivElement | null = null;
let ccPane: HTMLTextAreaElement | null = null;

async function settle(ms = 30) {
  await act(async () => {
    await new Promise((r) => setTimeout(r, ms));
  });
}

/** Poll (≤2 s) until `ready` holds. The caller asserts afterwards, so a timeout still names what is
 * wrong. ⚠️ Not a longer fixed settle: the lazy Prompt chunk takes as long as the vite transform
 * does, and on a cold cache that outlasted `settle` (the flake seen 2026-12-19). */
async function until(ready: () => boolean) {
  const deadline = Date.now() + 2000;
  while (!ready() && Date.now() < deadline) await settle(10);
}

const promptFocused = () =>
  document.activeElement?.closest(".right-panel-slot--prompt .cm-content") !=
  null;

async function mount(projectPath: string) {
  saveDraft(projectPath, DRAFT);
  mockWindows("main");
  mockIPC(
    (cmd) => {
      switch (cmd) {
        case "fs_tree":
        case "fs_index":
        case "docs_list":
        case "git_changed_files":
        case "git_recent_commits":
          return [];
        case "git_file_statuses":
          return {};
        case "remote_poll_catch_up":
          return { kind: "unchanged" };
        case "remote_host_substrates":
          return {
            "me@mini-host": { state: "developer", root: null, head: null },
          };
        default:
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  ccPane = document.createElement("textarea");
  ccPane.className = "xterm-helper-textarea";
  document.body.appendChild(ccPane);
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () =>
    root!.render(
      <RightPanelHost
        workspaceId="ws-focus"
        projectPath={projectPath}
        visible
        workspaceProfile={null}
        workspaceAgent={AGENT_CLAUDE}
        collapsed={false}
      />,
    ),
  );
  // The Prompt panel is `lazy()`. When it is the front panel, wait for its chunk and CM6 view.
  await settle();
  const el = host;
  if (promptFront(el))
    await until(
      () => el.querySelector(".right-panel-slot--prompt .cm-editor") !== null,
    );
  return el;
}

async function chord(key: string) {
  await act(async () => {
    document.dispatchEvent(
      new KeyboardEvent("keydown", {
        key,
        metaKey: true,
        shiftKey: true,
        bubbles: true,
        cancelable: true,
      }),
    );
  });
  await settle();
}

/** Put the focus in the stand-in CC pane, as an agent key does. */
function focusCcPane() {
  ccPane!.focus();
  expect(document.activeElement).toBe(ccPane);
}

function promptView(el: HTMLElement): EditorView {
  const editor = el.querySelector(".right-panel-slot--prompt .cm-editor");
  expect(editor, "the Prompt editor mounted").not.toBeNull();
  const view = EditorView.findFromDOM(editor as HTMLElement);
  expect(view).not.toBeNull();
  return view!;
}

/** The focus is in the Prompt editor and the caret sits at the end of the draft. */
async function expectPromptFocusedAtEnd(el: HTMLElement) {
  await until(promptFocused);
  const active = document.activeElement;
  expect(
    active?.closest(".right-panel-slot--prompt .cm-content"),
    `focus is in the Prompt editor (got ${active?.className})`,
  ).not.toBeNull();
  const view = promptView(el);
  expect(view.state.doc.toString()).toBe(DRAFT);
  expect(view.state.selection.main.head).toBe(DRAFT.length);
}

const promptFront = (el: HTMLElement) =>
  el
    .querySelector('[data-testid="panel-tab-prompt"]')
    ?.getAttribute("aria-selected") === "true";

afterEach(async () => {
  await act(async () => root?.unmount());
  await settle();
  host?.remove();
  ccPane?.remove();
  root = null;
  host = null;
  ccPane = null;
  clearDraft(LOCAL);
  clearDraft(REMOTE);
  resetHostSubstrateStoreForTests();
  clearMocks();
});

describe("⌘⇧O focuses the Prompt editor", () => {
  it("when the Prompt panel is ALREADY front (remote: Prompt is the only panel)", async () => {
    const el = await mount(REMOTE);
    expect(promptFront(el), "remote opens on Prompt").toBe(true);
    focusCcPane();
    await chord("O");
    await expectPromptFocusedAtEnd(el);
  });

  it("local: from another panel, and again once Prompt is already front", async () => {
    const el = await mount(LOCAL);
    expect(promptFront(el), "local opens on the Editor").toBe(false);

    // Becoming front.
    focusCcPane();
    await chord("O");
    expect(promptFront(el)).toBe(true);
    await expectPromptFocusedAtEnd(el);

    // Already front — the case that used to leave the focus in the CC pane.
    focusCcPane();
    await chord("O");
    await expectPromptFocusedAtEnd(el);
  });

  it("keeps the focus (caret to the end) when the Prompt editor already has it", async () => {
    const el = await mount(REMOTE);
    const view = promptView(el);
    await act(async () => {
      view.focus();
      view.dispatch({ selection: { anchor: 0 } });
    });
    await chord("O");
    await expectPromptFocusedAtEnd(el);
  });

  it("an old ⌘⇧O is not replayed by a later panel switch", async () => {
    const el = await mount(LOCAL);
    await chord("O");
    await expectPromptFocusedAtEnd(el);
    // Away to the Diff panel and back by a TAB CLICK, which is not a ⌘⇧O: the caret must stay
    // where the operator left it.
    const view = promptView(el);
    await act(async () => view.dispatch({ selection: { anchor: 2 } }));
    await chord("D");
    expect(promptFront(el)).toBe(false);
    await act(async () =>
      (
        el.querySelector('[data-testid="panel-tab-prompt"]') as HTMLElement
      ).click(),
    );
    await settle();
    expect(promptFront(el)).toBe(true);
    expect(view.state.selection.main.head).toBe(2);
  });

  it("other panel chords do not focus the Prompt editor", async () => {
    const el = await mount(LOCAL);
    await chord("O");
    await expectPromptFocusedAtEnd(el);
    focusCcPane();
    await chord("D");
    expect(document.activeElement).toBe(ccPane);
  });
});
