// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { act } from "react";
import { AGENT_AGY } from "../../../state/agentCaps";
import { calls, mountPicker, settle, teardownLive } from "./livePicker";

// M20 WP1 — "Open Folder…" on a live mount of the real picker (the consuming surface of the
// `add_project` wrapper). The native folder dialog is answered through its IPC
// (`plugin:dialog|open`), so the click → dialog → `add_project` → `onOpen` chain is the real one.
//
// What it pins: a RE-PICKED (already listed) folder sends `initial: null` — the M20 sheet's
// settings must never ride along on a re-pick — and still opens with the row's own agent and the
// `"no-fire"` door, with NO sheet. ⚠️ An UNLISTED folder goes through the new-project sheet
// (M20 WP2): that path is `pickerNewProjectSheetLive.test.tsx`. This file pins only the listed
// path, which M20 leaves unchanged.

const LISTED = "/p/listed";

afterEach(teardownLive);

async function openFolder(picked: string) {
  const { el, onOpen } = await mountPicker({
    projects: [
      {
        project_path: LISTED,
        display_name: "listed",
        last_opened_at: 2,
        agent: AGENT_AGY,
      },
    ],
    ipc: (cmd) => {
      if (cmd === "plugin:dialog|open") return picked;
      if (cmd === "add_project")
        return {
          project_path: picked,
          display_name: "listed",
          last_opened_at: 9,
          agent: AGENT_AGY,
        };
      return undefined;
    },
  });
  await act(async () => {
    el.querySelector<HTMLElement>(
      '[data-testid="picker-open-folder"]',
    )!.click();
  });
  await settle();
  return { el, onOpen };
}

describe("Open Folder… before the list has loaded", () => {
  // paydown-2026-12-24 WP5 — "listed?" is answered from the loaded list, so until the first load
  // settles a listed folder would get the new-project sheet and its choices would be dropped.
  const button = (el: ParentNode) =>
    el.querySelector<HTMLButtonElement>('[data-testid="picker-open-folder"]')!;

  async function mountHeld() {
    let resolve!: (v: unknown) => void;
    let reject!: (e: unknown) => void;
    const list = new Promise((res, rej) => {
      resolve = res;
      reject = rej;
    });
    const { el } = await mountPicker({
      projects: list as unknown as unknown[],
    });
    return { el, resolve, reject };
  }

  it("is disabled until the list lands", async () => {
    const { el, resolve } = await mountHeld();
    expect(button(el).disabled).toBe(true);
    resolve([]);
    await settle();
    expect(button(el).disabled).toBe(false);
  });

  it("is enabled after a FAILED load too", async () => {
    const { el, reject } = await mountHeld();
    expect(button(el).disabled).toBe(true);
    reject(new Error("bad projects.json"));
    await settle();
    expect(button(el).disabled).toBe(false);
  });
});

describe("Open Folder… on an already-listed folder", () => {
  it("adds through the wrapper with initial: null and opens with the row's agent", async () => {
    const { onOpen } = await openFolder(LISTED);
    const adds = calls.filter((c) => c.cmd === "add_project");
    expect(adds).toEqual([
      { cmd: "add_project", args: { path: LISTED, initial: null } },
    ]);
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onOpen).toHaveBeenCalledWith(LISTED, null, "no-fire", AGENT_AGY);
    // M20 WP2 — a listed folder never shows the new-project sheet.
    expect(
      document.querySelector('[data-testid="new-project-sheet"]'),
    ).toBeNull();
  });
});
