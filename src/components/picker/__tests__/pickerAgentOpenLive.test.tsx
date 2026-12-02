// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { AGENT_AGY, AGENT_CLAUDE } from "../../../state/agentCaps";
import {
  calls,
  mountPicker,
  pickerRow,
  settle,
  teardownLive,
} from "./livePicker";

// M19 WP4 Phase 1 (codify) — the picker's ONE open path carries the row's AGENT onto the new
// workspace, on a live mount of the real picker (the consuming surface).
//
// What each test pins, and the shape it catches:
//   - an `agy` row opens with `agy` as `onOpen`'s fourth argument (a dropped or hardcoded agent
//     would open every row as Claude Code, and every CC-only surface would come back);
//   - the workflow funnel on the open path takes the agent too: an `agy` row announced `restore`
//     (which the backend never sends for it, but a stale map could) carries NO inject action;
//   - an UNKNOWN stored agent opens as Claude Code (operator ruling at Phase 2 verify-human; WP2
//     refused it).

const CC = "/p/cc";
const AGY = "/p/agy";
const ODD = "/p/odd";

afterEach(teardownLive);

async function mount(announce: Record<string, string> = {}) {
  const onOpen = vi.fn();
  const { el } = await mountPicker({
    projects: [
      { project_path: CC, display_name: "cc", last_opened_at: 3 },
      {
        project_path: AGY,
        display_name: "agyrow",
        last_opened_at: 2,
        agent: AGENT_AGY,
      },
      {
        project_path: ODD,
        display_name: "odd",
        last_opened_at: 1,
        agent: "gemini-classic",
      },
    ],
    announce,
    onOpen,
    gateOn: true,
  });
  return { el, onOpen };
}

async function openRow(el: HTMLElement, name: string) {
  await act(async () => {
    pickerRow(el, name)
      .querySelector<HTMLElement>('[data-testid="picker-recent"]')!
      .click();
  });
  await settle();
}

describe("the picker open path carries the row's agent (M19 WP4)", () => {
  it("a Claude Code row opens with Claude (positive control)", async () => {
    const { el, onOpen } = await mount();
    await openRow(el, "cc");
    expect(onOpen.mock.calls).toEqual([[CC, null, "fire", AGENT_CLAUDE]]);
  });

  it("an agy row opens with agy", async () => {
    const { el, onOpen } = await mount();
    await openRow(el, "agyrow");
    expect(calls.filter((c) => c.cmd === "record_open")).toEqual([
      { cmd: "record_open", args: { path: AGY } },
    ]);
    expect(onOpen.mock.calls).toEqual([[AGY, null, "fire", AGENT_AGY]]);
  });

  it("an agy row never carries the workflow inject arm, even if a stale map announces it", async () => {
    const { el, onOpen } = await mount({
      [CC]: "restore",
      [AGY]: "restore",
    });
    await openRow(el, "agyrow");
    await openRow(el, "cc");
    expect(onOpen.mock.calls).toEqual([
      [AGY, null, "fire", AGENT_AGY],
      // Positive control: the same announcement on a Claude Code row IS the inject arm.
      [
        CC,
        { kind: "inject", command: "/session-restore" },
        "fire",
        AGENT_CLAUDE,
      ],
    ]);
  });

  it("an UNKNOWN stored agent opens as Claude Code (M19 WP4 operator ruling)", async () => {
    const { el, onOpen } = await mount();
    await openRow(el, "odd");
    expect(calls.filter((c) => c.cmd === "record_open")).toEqual([
      { cmd: "record_open", args: { path: ODD } },
    ]);
    expect(onOpen.mock.calls).toEqual([[ODD, null, "fire", AGENT_CLAUDE]]);
  });
});
