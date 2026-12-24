// @vitest-environment jsdom
// `restoreFocus`'s fallback through the REAL App, Workspace and XtermPane (only xterm itself is
// faked): a "+" dismiss after a ⌘⇧digit switch must focus the NEW center-stage terminal. Its
// sibling `pickerFocusWiring.test.tsx` stubs the pane, so it cannot see whether the handle the
// fallback calls reaches a real terminal.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import {
  bootIpc,
  settle,
  teardownIpc,
  uncaught,
} from "../components/workspace/__tests__/liveWorkspace";
import { installPaneShims } from "../components/workspace/__tests__/xtermFakes";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

vi.mock("@xterm/xterm", async () =>
  (await import("../components/workspace/__tests__/xtermFakes")).xtermModule(),
);
vi.mock("@xterm/addon-fit", async () =>
  (
    await import("../components/workspace/__tests__/xtermFakes")
  ).fitAddonModule(),
);
vi.mock("@xterm/addon-serialize", async () =>
  (
    await import("../components/workspace/__tests__/xtermFakes")
  ).serializeAddonModule(),
);
installPaneShims();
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

const LOCAL = "/tmp/scratch/scratch-a";
const LOCAL_B = "/tmp/scratch/scratch-b";

let root: Root | null = null;
let host: HTMLDivElement | null = null;

afterEach(async () => {
  await teardownIpc(root, host);
  root = null;
  host = null;
  expect(uncaught).toEqual([]);
});

async function bootApp() {
  bootIpc((cmd) => {
    if (cmd === "prune_missing_projects") return [];
    if (cmd === "list_projects")
      return [{ project_path: LOCAL, display_name: "scratch-a" }];
    if (cmd === "picker_announce_actions") return {};
    if (cmd === "cc_spawn") return "sid-1";
    return null;
  });
  const { default: App } = await import("../App");
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () => root!.render(<App />));
  await settle();
}

const filter = () =>
  host!.querySelector<HTMLInputElement>('[data-testid="picker-filter"]');
const overlay = () => host!.querySelector('[data-testid="picker-overlay"]');

async function summon() {
  const plus = host!.querySelector<HTMLElement>(
    '[data-testid="filmstrip-add-workspace"]',
  );
  if (!plus) throw new Error("no filmstrip + control");
  await act(async () => plus.click());
  await settle();
}

async function pressEscape() {
  await act(async () => {
    document.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
  });
  await settle();
}

describe("the + overlay's focus fallback on real CC panes", () => {
  it("a dismiss after a ⌘⇧digit switch focuses the NEW center-stage pane, never the background one", async () => {
    // paydown-2026-11-27 WP5. The saved restore target sits in the workspace that just went to
    // the background (`inert`). Live, focusing it is a no-op and focus was stranded on <body>;
    // jsdom does not enforce `inert`, so without the explicit check this test would see focus
    // land on the hidden pane instead. Either way the fix must hand focus to the visible pane.
    await bootApp();
    const seed = (window as { __seedWorkspace?: (p: string) => void })
      .__seedWorkspace!;
    await act(async () => seed(LOCAL));
    await settle();
    await act(async () => seed(LOCAL_B));
    await settle();
    const spaces = [...host!.querySelectorAll<HTMLElement>(".workspace")];
    expect(spaces).toHaveLength(2);
    const paneOf = new Map(
      spaces.map((ws) => [
        ws,
        ws.querySelector<HTMLTextAreaElement>(".xterm-helper-textarea")!,
      ]),
    );
    for (const ws of spaces) expect(paneOf.get(ws)).toBeInstanceOf(Element);
    const visible = () => spaces.find((w) => w.dataset.visible === "true")!;
    const before = visible();
    paneOf.get(before)!.focus();

    await summon();
    expect(document.activeElement).toBe(filter());
    // Switch to the OTHER workspace with the overlay still open (App's real capture listener).
    const otherIndex = spaces.indexOf(before) === 0 ? 2 : 1;
    await act(async () => {
      document.activeElement!.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: String(otherIndex),
          code: `Digit${otherIndex}`,
          metaKey: true,
          shiftKey: true,
          bubbles: true,
          cancelable: true,
        }),
      );
    });
    await settle();
    const after = visible();
    expect(after).not.toBe(before);
    expect(before.hasAttribute("inert")).toBe(true);

    // The switch itself focuses the new pane. Put focus back in the overlay (a click in its filter),
    // so only the dismiss's own fallback can hand it on.
    await act(async () => filter()!.focus());
    expect(document.activeElement).toBe(filter());
    await pressEscape();
    expect(overlay()).toBeNull();
    expect(document.activeElement).not.toBe(paneOf.get(before));
    expect(document.activeElement).toBe(paneOf.get(after));
  });
});
