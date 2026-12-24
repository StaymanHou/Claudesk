// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { ConfirmModal } from "../workspace/editor/ConfirmModal";
import { NewProjectSheet } from "../picker/NewProjectSheet";
import type { SheetContext } from "../picker/newProjectSheetLines";
import { AGENT_AGY, AGENT_CLAUDE } from "../../state/agentCaps";
import { mountLive, teardownLive } from "../picker/__tests__/livePicker";

// paydown-2026-12-24 WP5 — Tab stays inside the two dialogs. jsdom has no native Tab, so where
// focus goes here is `trapTab`'s doing alone, and `defaultPrevented` shows the browser's own Tab
// is off.

afterEach(teardownLive);

const byId = (id: string) =>
  document.querySelector<HTMLElement>(`[data-testid="${id}"]`)!;
const focusedId = () =>
  (document.activeElement as HTMLElement | null)?.dataset.testid;

/** Press a key on whatever has focus; returns whether the native action was prevented. */
async function press(key: string, init: KeyboardEventInit = {}) {
  const e = new KeyboardEvent("keydown", {
    key,
    bubbles: true,
    cancelable: true,
    ...init,
  });
  await act(async () => {
    document.activeElement!.dispatchEvent(e);
  });
  return e.defaultPrevented;
}

async function walk(n: number, init?: KeyboardEventInit) {
  const seen: (string | undefined)[] = [];
  for (let i = 0; i < n; i++) {
    expect(await press("Tab", init)).toBe(true);
    seen.push(focusedId());
  }
  return seen;
}

/** A mousedown on `el`; returns whether moving focus was prevented. */
async function mouseDown(el: HTMLElement) {
  const e = new MouseEvent("mousedown", { bubbles: true, cancelable: true });
  await act(async () => {
    el.dispatchEvent(e);
  });
  return e.defaultPrevented;
}

const ctx: SheetContext = {
  availability: { [AGENT_CLAUDE]: true, [AGENT_AGY]: true },
  profiles: [{ name: "work", config_dir: "/c/work", provenance: "created" }],
  workflowApplicable: () => true,
};

const sheet = (onSubmit: () => Promise<string | null>, onCancel = vi.fn()) => (
  <>
    <button data-testid="behind">behind</button>
    <NewProjectSheet
      path="/p/new"
      name="new"
      ctx={ctx}
      onCancel={onCancel}
      onSubmit={onSubmit}
    />
  </>
);

const confirm = (escValue: "cancel" | null, onChoose = vi.fn()) => (
  <>
    <textarea data-testid="behind" />
    <ConfirmModal
      spec={{
        title: "T",
        message: "M",
        escValue,
        buttons: [
          { id: "cancel", label: "Cancel", value: "cancel" },
          { id: "keep", label: "Keep", value: "keep", variant: "primary" },
        ],
      }}
      onChoose={onChoose}
    />
  </>
);

describe("the new-project sheet", () => {
  it("Tab and ⇧Tab cycle through every control, in order, and never leave", async () => {
    await mountLive(
      sheet(async () => null),
      () => null,
    );
    const order = [
      "new-project-agent",
      "new-project-profile",
      "new-project-model",
      "new-project-drive-mode",
      "new-project-cancel",
      "new-project-open",
    ];
    expect(focusedId()).toBe("new-project-open");
    expect(await walk(7)).toEqual([...order, order[0]]);
    expect(await walk(6, { shiftKey: true })).toEqual([
      ...[...order].reverse(),
    ]);
  });

  it("while an Open is running, focus stays inside and a backdrop press moves nothing", async () => {
    const onCancel = vi.fn();
    await mountLive(
      sheet(() => new Promise(() => {}), onCancel),
      () => null,
    );
    await act(async () => byId("new-project-open").click());
    expect((byId("new-project-open") as HTMLButtonElement).disabled).toBe(true);
    expect(focusedId()).toBe("new-project-sheet");
    expect(await mouseDown(byId("new-project-layer"))).toBe(true);
    expect(onCancel).not.toHaveBeenCalled();
    // The disabled buttons are skipped: the last stop is the drive mode, then back to the agent.
    expect(await walk(5)).toEqual([
      "new-project-agent",
      "new-project-profile",
      "new-project-model",
      "new-project-drive-mode",
      "new-project-agent",
    ]);
  });
});

describe("the new-project sheet after a refused open", () => {
  it("gives focus back to Open, so Enter retries", async () => {
    await mountLive(
      sheet(async () => "refused"),
      () => null,
    );
    await act(async () => byId("new-project-open").click());
    expect(byId("new-project-error").textContent).toBe("refused");
    expect(focusedId()).toBe("new-project-open");
  });

  it("leaves focus in the model field when that is where Enter was pressed", async () => {
    await mountLive(
      sheet(async () => "refused"),
      () => null,
    );
    byId("new-project-model").focus();
    await act(async () =>
      (byId("new-project-sheet") as HTMLFormElement).requestSubmit(),
    );
    expect(byId("new-project-error").textContent).toBe("refused");
    expect(focusedId()).toBe("new-project-model");
  });
});

describe("ConfirmModal", () => {
  it("Tab and ⇧Tab cycle through its buttons", async () => {
    await mountLive(confirm("cancel"), () => null);
    expect(focusedId()).toBe("confirm-keep");
    expect(await walk(3)).toEqual([
      "confirm-cancel",
      "confirm-keep",
      "confirm-cancel",
    ]);
    expect(await walk(2, { shiftKey: true })).toEqual([
      "confirm-keep",
      "confirm-cancel",
    ]);
  });

  it("after a click on its text (focus on the dialog itself) Tab still lands inside", async () => {
    await mountLive(confirm("cancel"), () => null);
    const dialog = document.querySelector<HTMLElement>(".confirm-dialog")!;
    dialog.focus();
    expect(document.activeElement).toBe(dialog);
    expect(await walk(1)).toEqual(["confirm-cancel"]);
    dialog.focus();
    expect(await walk(1, { shiftKey: true })).toEqual(["confirm-keep"]);
  });

  it("a backdrop press on a must-choose dialog keeps focus and chooses nothing", async () => {
    const onChoose = vi.fn();
    await mountLive(confirm(null, onChoose), () => null);
    expect(await mouseDown(byId("confirm-dialog"))).toBe(true);
    expect(onChoose).not.toHaveBeenCalled();
  });

  it("a Tab OUTSIDE it is left alone: the terminal beside a panel dialog keeps its Tab", async () => {
    await mountLive(confirm("cancel"), () => null);
    byId("behind").focus();
    expect(await press("Tab")).toBe(false);
    expect(focusedId()).toBe("behind");
  });

  it("⌃Tab and ⌘Tab are not the dialog's", async () => {
    await mountLive(confirm("cancel"), () => null);
    expect(await press("Tab", { ctrlKey: true })).toBe(false);
    expect(await press("Tab", { metaKey: true })).toBe(false);
    expect(focusedId()).toBe("confirm-keep");
  });
});
