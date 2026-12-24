// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { AGENT_AGY, AGENT_CLAUDE } from "../../../state/agentCaps";
import {
  calls,
  mountPicker,
  pickerRow,
  setNativeValue,
  settle,
  teardownLive,
} from "./livePicker";

// M19 WP4 Phase 2 — the picker's AGENT line on a live mount of the real picker (the consuming
// surface): the availability read, the native <select>, the commit and its effect on the open
// path, the open-project lock (D2), and the Phase 2 verify-human revisions (the line comes first;
// picking agy on a profile row resets the profile; a switch drops the row's announcement).

const ONE = "/p/one";
const TWO = "/p/two";
const PROF = "/p/prof";
const AGY_ROW = "/p/agyrow";

afterEach(teardownLive);

async function mount(
  opts: {
    availability?: Record<string, boolean>;
    openProjectPaths?: string[];
    announce?: Record<string, string> | (() => unknown);
  } = {},
) {
  const onOpen = vi.fn();
  const { el } = await mountPicker({
    projects: [
      { project_path: ONE, display_name: "one", last_opened_at: 4 },
      { project_path: TWO, display_name: "two", last_opened_at: 3 },
      {
        project_path: PROF,
        display_name: "prof",
        last_opened_at: 2,
        profile: "neo",
      },
      {
        project_path: AGY_ROW,
        display_name: "agyrow",
        last_opened_at: 1,
        agent: AGENT_AGY,
      },
    ],
    profiles: [
      {
        name: "neo",
        config_dir: "/u/.config/claude-neo",
        provenance: "adopted",
      },
    ],
    ipc: (cmd) => {
      if (cmd === "agent_availability")
        return opts.availability ?? { [AGENT_CLAUDE]: true, [AGENT_AGY]: true };
      return undefined;
    },
    openProjectPaths: opts.openProjectPaths,
    announce: opts.announce,
    onOpen,
    gateOn: true,
  });
  return { el, onOpen };
}

const q = (row: HTMLElement, id: string) =>
  row.querySelector<HTMLElement>(`[data-testid="${id}"]`);

/** Press a button in the open confirmation dialog (fails loudly when there is none). */
async function choose(el: HTMLElement, id: "switch" | "cancel") {
  const btn = document.querySelector<HTMLElement>(
    `[data-testid="confirm-${id}"]`,
  );
  expect(btn, `a confirmation dialog with "${id}"`).not.toBeNull();
  await act(async () => btn!.click());
  await settle();
  void el;
}

async function openSelect(el: HTMLElement, name: string) {
  await act(async () => {
    q(pickerRow(el, name), "project-agent-line")!.click();
  });
  await settle();
  return q(pickerRow(el, name), "project-agent-select") as HTMLSelectElement;
}

describe("the picker's agent line (M19 WP4 Phase 2)", () => {
  it("availability is read ONCE for the whole picker, never per row", async () => {
    await mount();
    expect(calls.filter((c) => c.cmd === "agent_availability")).toHaveLength(1);
  });

  it("with agy available every local row has a line; the select offers exactly the two agents", async () => {
    const { el } = await mount();
    for (const name of ["one", "two", "prof", "agyrow"])
      expect(q(pickerRow(el, name), "project-agent-line"), name).not.toBeNull();
    const select = await openSelect(el, "one");
    expect([...select.options].map((o) => [o.value, o.disabled])).toEqual([
      [AGENT_CLAUDE, false],
      [AGENT_AGY, false],
    ]);
  });

  it("the agent line is the FIRST line of the cell (it decides which others exist)", async () => {
    const { el } = await mount();
    const cell = q(pickerRow(el, "prof"), "picker-recent-model")!;
    const ids = [...cell.querySelectorAll("[data-testid]")].map((e) =>
      e.getAttribute("data-testid"),
    );
    expect(ids[0]).toBe("project-agent-line");
    expect(ids.indexOf("project-profile-line")).toBeGreaterThan(0);
  });

  it("on a profile row agy is selectable, and picking it resets the row to the default profile", async () => {
    const { el } = await mount();
    const select = await openSelect(el, "prof");
    expect([...select.options].map((o) => [o.value, o.disabled])).toEqual([
      [AGENT_CLAUDE, false],
      [AGENT_AGY, false],
    ]);
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    // P2.verify-human.7 — the switch would lose the profile, so it asks first.
    await choose(el, "switch");
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toEqual([
      { cmd: "project_set_agent", args: { path: PROF, agent: AGENT_AGY } },
    ]);
    expect(q(pickerRow(el, "prof"), "project-profile-line")).toBeNull();
    // Back to Claude: the profile the agy switch reset is the DEFAULT now (backend did it in the
    // same write), and the cell says so rather than resurrecting "neo".
    const back = await openSelect(el, "prof");
    await act(async () => setNativeValue(back, AGENT_CLAUDE));
    await settle();
    expect(q(pickerRow(el, "prof"), "project-profile-line")!.textContent).toBe(
      "Profile: default",
    );
  });

  it("a switch drops the row's ↻ continue at once (the backend cleared its flag)", async () => {
    // The re-read never answers, so what is asserted is the immediate drop alone.
    let reads = 0;
    const { el } = await mount({
      announce: () =>
        reads++ === 0
          ? { [ONE]: "continue", [TWO]: "continue" }
          : new Promise(() => {}),
    });
    const label = (name: string) =>
      q(pickerRow(el, name), "picker-recent-announce");
    expect(label("one")).not.toBeNull();
    const select = await openSelect(el, "one");
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    // The pending resume would be lost, so it asks first.
    await choose(el, "switch");
    expect(label("one")).toBeNull();
    // Only THAT row: another row's announcement stays.
    expect(label("two")).not.toBeNull();
  });

  it("a restore row switched to agy and back still opens with /session-restore", async () => {
    // paydown-2026-12-24 WP5: `.session.md` survives an agent switch; only the unclean flag is
    // cleared. The re-read fails here, so the kept entry is what must carry the restore.
    let reads = 0;
    const { el, onOpen } = await mount({
      announce: () => {
        if (reads++ > 0) throw new Error("announce unavailable");
        return { [ONE]: "restore" };
      },
    });
    for (const agent of [AGENT_AGY, AGENT_CLAUDE]) {
      const select = await openSelect(el, "one");
      await act(async () => setNativeValue(select, agent));
      await settle();
    }
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toHaveLength(2);
    expect(
      q(pickerRow(el, "one"), "picker-recent-announce")?.textContent,
    ).toContain("/session-restore");
    await act(async () =>
      pickerRow(el, "one")
        .querySelector<HTMLElement>("button.picker-recent")!
        .click(),
    );
    await settle();
    expect(onOpen).toHaveBeenCalledWith(
      ONE,
      { kind: "inject", command: "/session-restore" },
      "fire",
      AGENT_CLAUDE,
    );
  });

  it("a switch re-reads the announcements: a restore the flag was hiding appears", async () => {
    // The unclean flag beats `.session.md`, so a ↻ continue row can have a pointer underneath.
    let now: Record<string, string> = { [ONE]: "continue", [TWO]: "restore" };
    const { el } = await mount({ announce: () => now });
    now = { [ONE]: "restore", [TWO]: "restore" };
    for (const agent of [AGENT_AGY, AGENT_CLAUDE]) {
      const select = await openSelect(el, "one");
      await act(async () => setNativeValue(select, agent));
      await settle();
      if (agent === AGENT_AGY) await choose(el, "switch");
    }
    for (const name of ["one", "two"])
      expect(
        q(pickerRow(el, name), "picker-recent-announce")?.textContent,
      ).toContain("/session-restore");
  });

  it("only the NEWEST re-read applies: a slow older one cannot put a retired label back", async () => {
    const pending: ((v: unknown) => void)[] = [];
    let reads = 0;
    const { el } = await mount({
      announce: () =>
        reads++ === 0 ? {} : new Promise((resolve) => pending.push(resolve)),
    });
    for (const agent of [AGENT_AGY, AGENT_CLAUDE]) {
      const select = await openSelect(el, "one");
      await act(async () => setNativeValue(select, agent));
      await settle();
    }
    // The switch to agy tells the picker twice (agent, then the profile reset), the way back once.
    expect(pending).toHaveLength(3);
    const label = () => q(pickerRow(el, "one"), "picker-recent-announce");
    pending[2]({ [ONE]: "restore" });
    await settle();
    expect(label()?.textContent).toContain("/session-restore");
    pending[0]({ [ONE]: "continue" });
    await settle();
    expect(label()?.textContent).toContain("/session-restore");
  });

  it("without agy no Claude Code row has a line, and the agy row's line is read-only", async () => {
    const { el } = await mount({ availability: { [AGENT_CLAUDE]: true } });
    for (const name of ["one", "two", "prof"])
      expect(q(pickerRow(el, name), "project-agent-line"), name).toBeNull();
    const line = q(pickerRow(el, "agyrow"), "project-agent-line")!;
    expect(line.textContent).toBe("Agent: agy");
    expect(line.getAttribute("aria-disabled")).toBe("true");
    await act(async () => line.click());
    await settle();
    expect(q(pickerRow(el, "agyrow"), "project-agent-select")).toBeNull();
  });

  it("picking agy persists it, hides the CC-only lines at once, and the NEXT open carries agy", async () => {
    const { el, onOpen } = await mount();
    expect(q(pickerRow(el, "one"), "picker-recent-model-line")).not.toBeNull();
    const select = await openSelect(el, "one");
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toEqual([
      { cmd: "project_set_agent", args: { path: ONE, agent: AGENT_AGY } },
    ]);
    const row = pickerRow(el, "one");
    expect(q(row, "project-agent-line")!.textContent).toBe("Agent: agy");
    for (const id of [
      "project-profile-line",
      "picker-recent-model-line",
      "picker-recent-mode-line",
    ])
      expect(q(row, id), id).toBeNull();
    // The open path reads the folded-back row: the switch reaches the workspace.
    await act(async () => q(row, "picker-recent")!.click());
    await settle();
    expect(onOpen.mock.calls.at(-1)?.[3]).toBe(AGENT_AGY);
  });

  it("switching back to Claude sends Claude's wire value and brings the lines back", async () => {
    const { el } = await mount();
    const select = await openSelect(el, "agyrow");
    await act(async () => setNativeValue(select, AGENT_CLAUDE));
    await settle();
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toEqual([
      {
        cmd: "project_set_agent",
        args: { path: AGY_ROW, agent: AGENT_CLAUDE },
      },
    ]);
    expect(
      q(pickerRow(el, "agyrow"), "picker-recent-model-line"),
    ).not.toBeNull();
  });

  it("an OPEN project's agent line is read-only (D2)", async () => {
    const { el } = await mount({ openProjectPaths: [ONE] });
    const line = q(pickerRow(el, "one"), "project-agent-line")!;
    expect(line.getAttribute("aria-disabled")).toBe("true");
    await act(async () => line.click());
    await settle();
    expect(q(pickerRow(el, "one"), "project-agent-select")).toBeNull();
  });

  // P2.verify-human.7 — "if an action is going to delete something and can't be easily undone,
  // a confirmation is needed always" (operator, 2026-12-02).
  it("a lossy switch asks first, and Cancel changes nothing", async () => {
    const { el } = await mount({ announce: { [ONE]: "continue" } });
    const select = await openSelect(el, "one");
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    const dialog = document.querySelector('[data-testid="confirm-dialog"]');
    expect(dialog?.textContent).toContain("Switch one to agy?");
    // ⚠️ Portaled out of the row, into a FIXED layer on <body> (rendered in place it sat inside
    // the row and inherited the cell's no-wrap, right-aligned text).
    expect(pickerRow(el, "one").contains(dialog)).toBe(false);
    expect(
      dialog?.closest('[data-testid="agent-switch-layer"]')?.parentElement,
    ).toBe(document.body);
    expect(dialog?.textContent).toContain("continue");
    await choose(el, "cancel");
    expect(document.querySelector('[data-testid="confirm-dialog"]')).toBeNull();
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toEqual([]);
    expect(q(pickerRow(el, "one"), "project-agent-line")!.textContent).toBe(
      "Agent: claude",
    );
    expect(q(pickerRow(el, "one"), "picker-recent-announce")).not.toBeNull();
  });

  it("a switch that loses nothing does not ask", async () => {
    const { el } = await mount();
    const select = await openSelect(el, "two");
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    expect(document.querySelector('[data-testid="confirm-dialog"]')).toBeNull();
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toEqual([
      { cmd: "project_set_agent", args: { path: TWO, agent: AGENT_AGY } },
    ]);
  });

  // ── Codify (Phase 2) ─────────────────────────────────────────────────────────────────────
  it("the profile reset survives a row remount (the picker's recents were told)", async () => {
    // A filter round trip unmounts the row and re-seeds its cell from `recents`: without the
    // cell's `onProfileCommitted(null)` on the agy switch, the row would come back as "neo".
    const { el } = await mount();
    const select = await openSelect(el, "prof");
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    await choose(el, "switch");
    const filter = el.querySelector<HTMLInputElement>(
      '[data-testid="picker-filter"]',
    )!;
    await act(async () => setNativeValue(filter, "one"));
    await settle();
    expect(el.textContent).not.toContain("/p/prof");
    await act(async () => setNativeValue(filter, ""));
    await settle();
    expect(q(pickerRow(el, "prof"), "project-agent-line")!.textContent).toBe(
      "Agent: agy",
    );
    const back = await openSelect(el, "prof");
    await act(async () => setNativeValue(back, AGENT_CLAUDE));
    await settle();
    expect(q(pickerRow(el, "prof"), "project-profile-line")!.textContent).toBe(
      "Profile: default",
    );
  });

  it("Esc on the confirmation cancels: nothing is written", async () => {
    const { el } = await mount();
    const select = await openSelect(el, "prof");
    await act(async () => setNativeValue(select, AGENT_AGY));
    await settle();
    const backdrop = document.querySelector<HTMLElement>(
      '[data-testid="confirm-dialog"]',
    )!;
    await act(async () => {
      backdrop.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      );
    });
    await settle();
    expect(document.querySelector('[data-testid="confirm-dialog"]')).toBeNull();
    expect(calls.filter((c) => c.cmd === "project_set_agent")).toEqual([]);
    expect(q(pickerRow(el, "prof"), "project-profile-line")!.textContent).toBe(
      "Profile: neo",
    );
  });
});
