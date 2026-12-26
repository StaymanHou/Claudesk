// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import {
  buildFocusMessage,
  buildWorkspacesMessage,
  PUBLISH_DEBOUNCE_MS,
  useCompanionPublisher,
  type PublisherTile,
} from "../snapshotPublisher";
import {
  noteFocus,
  resetCompanionStoreForTests,
  setRightTab,
  setWorkspaceCommands,
} from "../companionStore";
import type { WireWorkspaceState } from "../../state/workspaceStatus";

// M21 WP3 — the snapshot publisher (arch §F): the pure builders, then the hook LIVE against
// `mockIPC` (what `companion_publish` actually receives, and when).

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

const tile = (
  id: string,
  name: string,
  extra: Partial<PublisherTile> = {},
): PublisherTile => ({
  id,
  project_path: `/p/${name}`,
  display_name: name,
  agent: "claude",
  ...extra,
});

const idle = (): WireWorkspaceState => "idle";
const noLink = () => undefined;
const noCmds = () => [];

describe("buildWorkspacesMessage", () => {
  it("lists the tiles in filmstrip order with slots, names, agent, remote, state, commands", () => {
    const msg = buildWorkspacesMessage(
      [
        tile("ws-2", "b"),
        tile("ws-1", "a", { agent: "agy" }),
        tile("ws-3", "r", { project_path: "ssh://me@host/x" }),
      ],
      (id) => (id === "ws-1" ? "awaiting_input" : "idle"),
      (id) =>
        id === "ws-3" ? { status: "reconnecting", host: "host" } : undefined,
      (id) => (id === "ws-2" ? ["clear", "session_restore"] : []),
    );
    expect(msg.items).toEqual([
      {
        slot: 1,
        workspace_id: "ws-2",
        name: "b",
        display_state: "idle",
        remote: false,
        agent: "claude",
        commands: ["clear", "session_restore"],
      },
      {
        slot: 2,
        workspace_id: "ws-1",
        name: "a",
        display_state: "awaiting_input",
        remote: false,
        agent: "agy",
        commands: [],
      },
      {
        slot: 3,
        workspace_id: "ws-3",
        name: "r",
        display_state: "idle",
        remote: true,
        link: { status: "reconnecting", host: "host" },
        agent: "claude",
        commands: [],
      },
    ]);
  });

  it("no slot past the ninth tile (⌘⇧digit stops at 9)", () => {
    const tiles = Array.from({ length: 10 }, (_, i) =>
      tile(`ws-${i}`, `w${i}`),
    );
    const items = buildWorkspacesMessage(tiles, idle, noLink, noCmds).items;
    expect(items[8].slot).toBe(9);
    expect(items[9].slot).toBeNull();
  });
});

describe("buildFocusMessage", () => {
  const surface = () => "prompt" as const;
  it("picker open → panel picker (even with a center stage)", () => {
    expect(
      buildFocusMessage({
        pickerOpen: true,
        centerId: "ws-1",
        surfaceFor: surface,
        rightTabOf: () => "docs",
        claudeskActive: true,
      }),
    ).toEqual({
      claudesk_active: true,
      workspace_id: "ws-1",
      panel: "picker",
      right_tab: "docs",
    });
  });
  it("center stage → its focus surface", () => {
    expect(
      buildFocusMessage({
        pickerOpen: false,
        centerId: "ws-1",
        surfaceFor: surface,
        rightTabOf: () => "docs",
        claudeskActive: false,
      }),
    ).toEqual({
      claudesk_active: false,
      workspace_id: "ws-1",
      panel: "prompt",
      right_tab: "docs",
    });
  });
  it("no center stage → other, no workspace_id and no right_tab", () => {
    expect(
      buildFocusMessage({
        pickerOpen: false,
        centerId: null,
        surfaceFor: surface,
        rightTabOf: () => "docs",
        claudeskActive: true,
      }),
    ).toEqual({ claudesk_active: true, panel: "other" });
  });
});

// ---- the hook, live ------------------------------------------------------------------------

interface Props {
  enabled: boolean;
  tiles: PublisherTile[];
  centerId: string | null;
  pickerOpen?: boolean;
  status?: (id: string) => WireWorkspaceState;
}

function Harness(p: Props) {
  useCompanionPublisher({
    enabled: p.enabled,
    tiles: p.tiles,
    displayStateFor: p.status ?? idle,
    linkFor: noLink,
    centerId: p.centerId,
    pickerOpen: p.pickerOpen ?? false,
  });
  return null;
}

let root: Root | null = null;
const published: { kind: string; body: Record<string, unknown> }[] = [];

async function wait(ms = PUBLISH_DEBOUNCE_MS + 40) {
  await act(async () => {
    await new Promise((r) => setTimeout(r, ms));
  });
}

async function render(p: Props) {
  if (!root) {
    published.length = 0;
    mockWindows("main");
    mockIPC((cmd, args) => {
      if (cmd === "companion_publish") {
        const a = args as { kind: string; body: Record<string, unknown> };
        published.push({ kind: a.kind, body: a.body });
      }
      return null;
    });
    root = createRoot(document.createElement("div"));
  }
  await act(async () => root!.render(<Harness {...p} />));
  await wait();
}

const kinds = () => published.map((p) => p.kind);
const lastOf = (kind: string) =>
  [...published].reverse().find((p) => p.kind === kind)?.body;
const names = () =>
  (lastOf("workspaces")?.items as { name: string }[]).map((i) => i.name);

afterEach(async () => {
  await act(async () => root?.unmount());
  root = null;
  resetCompanionStoreForTests();
  clearMocks();
});

describe("useCompanionPublisher", () => {
  it("sends NOTHING while the link is off", async () => {
    await render({
      enabled: false,
      tiles: [tile("ws-1", "a")],
      centerId: "ws-1",
    });
    await render({
      enabled: false,
      tiles: [tile("ws-1", "renamed")],
      centerId: "ws-1",
    });
    expect(published).toEqual([]);
  });

  it("turning the link on publishes both at once; an unchanged re-render publishes nothing", async () => {
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: false, tiles, centerId: "ws-1" });
    await render({ enabled: true, tiles, centerId: "ws-1" });
    expect(kinds()).toEqual(["workspaces", "focus"]);
    expect(lastOf("focus")).toMatchObject({
      workspace_id: "ws-1",
      panel: "terminal",
    });
    await render({ enabled: true, tiles: [...tiles], centerId: "ws-1" });
    expect(kinds()).toEqual(["workspaces", "focus"]);
  });

  it("open, reorder, rename, close each republish workspaces (and only workspaces)", async () => {
    const a = tile("ws-1", "a");
    const b = tile("ws-2", "b");
    await render({ enabled: true, tiles: [a], centerId: "ws-1" });
    await render({ enabled: true, tiles: [a, b], centerId: "ws-1" });
    expect(names()).toEqual(["a", "b"]);
    await render({ enabled: true, tiles: [b, a], centerId: "ws-1" });
    expect(names()).toEqual(["b", "a"]);
    await render({
      enabled: true,
      tiles: [{ ...b, display_name: "b2" }, a],
      centerId: "ws-1",
    });
    expect(names()).toEqual(["b2", "a"]);
    await render({ enabled: true, tiles: [a], centerId: "ws-1" });
    expect(names()).toEqual(["a"]);
    expect(kinds().filter((k) => k === "focus")).toHaveLength(1);
  });

  it("a status change republishes the item's display_state", async () => {
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    await render({
      enabled: true,
      tiles,
      centerId: "ws-1",
      status: () => "awaiting_input",
    });
    const items = lastOf("workspaces")?.items as { display_state: string }[];
    expect(items[0].display_state).toBe("awaiting_input");
  });

  it("the store's commands and focus record reach the phone", async () => {
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    await act(async () => {
      setWorkspaceCommands("ws-1", ["clear"]);
      noteFocus("ws-1", "prompt");
    });
    await wait();
    const items = lastOf("workspaces")?.items as { commands: string[] }[];
    expect(items[0].commands).toEqual(["clear"]);
    expect(lastOf("focus")).toMatchObject({ panel: "prompt" });
  });

  it("switching the center stage's right tab republishes focus; a background one's does not", async () => {
    const tiles = [tile("ws-1", "a"), tile("ws-2", "b")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    const focuses = () => published.filter((p) => p.kind === "focus").length;
    await act(async () => setRightTab("ws-1", "docs"));
    await wait();
    expect(lastOf("focus")).toMatchObject({ right_tab: "docs" });
    await act(async () => setRightTab("ws-1", "editor"));
    await wait();
    expect(lastOf("focus")).toMatchObject({ right_tab: "editor" });
    const before = focuses();
    await act(async () => setRightTab("ws-2", "diff"));
    await wait();
    expect(focuses()).toBe(before);
  });

  it("a picker opening sets focus.panel = picker", async () => {
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    await render({ enabled: true, tiles, centerId: "ws-1", pickerOpen: true });
    expect(lastOf("focus")).toMatchObject({ panel: "picker" });
  });

  it("a burst of changes inside the debounce is ONE publish, and no rAF is used", async () => {
    const raf = vi.spyOn(window, "requestAnimationFrame");
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    const before = published.length;
    await act(async () => {
      root!.render(
        <Harness enabled tiles={[tile("ws-1", "x")]} centerId="ws-1" />,
      );
      root!.render(
        <Harness enabled tiles={[tile("ws-1", "y")]} centerId="ws-1" />,
      );
      root!.render(
        <Harness enabled tiles={[tile("ws-1", "z")]} centerId="ws-1" />,
      );
    });
    await wait();
    expect(published.slice(before).map((p) => p.kind)).toEqual(["workspaces"]);
    expect(names()).toEqual(["z"]);
    expect(raf).not.toHaveBeenCalled();
    raf.mockRestore();
  });

  it("off → on republishes both even when nothing changed (a reconnecting phone gets a fresh copy)", async () => {
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    await render({ enabled: false, tiles, centerId: "ws-1" });
    await render({ enabled: true, tiles, centerId: "ws-1" });
    expect(kinds()).toEqual(["workspaces", "focus", "workspaces", "focus"]);
  });

  it("claudesk_active follows the window's focus and blur", async () => {
    const hasFocus = vi.spyOn(document, "hasFocus").mockReturnValue(true);
    const tiles = [tile("ws-1", "a")];
    await render({ enabled: true, tiles, centerId: "ws-1" });
    expect(lastOf("focus")).toMatchObject({ claudesk_active: true });
    hasFocus.mockReturnValue(false);
    await act(async () => {
      window.dispatchEvent(new Event("blur"));
    });
    await wait();
    expect(lastOf("focus")).toMatchObject({ claudesk_active: false });
    hasFocus.mockReturnValue(true);
    await act(async () => {
      window.dispatchEvent(new Event("focus"));
    });
    await wait();
    expect(lastOf("focus")).toMatchObject({ claudesk_active: true });
    hasFocus.mockRestore();
  });
});
