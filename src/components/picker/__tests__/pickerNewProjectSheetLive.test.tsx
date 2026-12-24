// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { PickerOverlay } from "../PickerOverlay";
import { AGENT_AGY, AGENT_CLAUDE } from "../../../state/agentCaps";
import {
  calls,
  mountLive,
  mountPicker,
  setGate,
  setNativeValue,
  settle,
  teardownLive,
} from "./livePicker";

// M20 WP2 — Open Folder… on an UNLISTED folder, on a live mount of the real picker
// (`arch/session-resumption.md` §S.1). The native folder dialog is answered through its IPC
// (`plugin:dialog|open`), so click → dialog → sheet → `add_project` → `onOpen` is the real chain.
// The LISTED folder's unchanged path is `pickerOpenFolderLive.test.tsx`.
//
// ⚠️ This file is also the CALLER half of arm 4's `"4 ROW-CELL/newProjectSheetLines"` subject
// (`offInvariantGuard.test.ts` proves the derivation; this proves the picker hands it the gate):
// see "the drive-mode line follows the gate".

const LISTED = "/p/listed";
const NEW = "/scratch/brand-new";

afterEach(teardownLive);

interface Opts {
  availability?: Record<string, boolean>;
  gateOn?: boolean;
  addProject?: (args: Record<string, unknown>) => unknown;
}

async function pickUnlisted(o: Opts = {}) {
  const { el, onOpen } = await mountPicker({
    projects: [
      { project_path: LISTED, display_name: "listed", last_opened_at: 2 },
    ],
    profiles: [{ name: "work", config_dir: "/c/work", provenance: "created" }],
    gateOn: o.gateOn,
    ipc: (cmd, args) => {
      if (cmd === "agent_availability")
        return o.availability ?? { [AGENT_CLAUDE]: true, [AGENT_AGY]: true };
      if (cmd === "plugin:dialog|open") return NEW;
      if (cmd === "add_project")
        return o.addProject
          ? o.addProject(args)
          : {
              project_path: NEW,
              display_name: "brand-new",
              last_opened_at: 9,
              agent: (args.initial as { agent: string | null } | null)?.agent,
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

const q = <T extends Element = HTMLElement>(id: string) =>
  document.querySelector<T>(`[data-testid="${id}"]`);
const adds = () => calls.filter((c) => c.cmd === "add_project");

async function click(id: string) {
  await act(async () => q(id)!.click());
  await settle();
}

describe("Open Folder… on an unlisted folder shows the new-project sheet", () => {
  it("shows the sheet, portaled into the fixed dialog layer, and writes nothing yet", async () => {
    const { el, onOpen } = await pickUnlisted();
    const sheet = q("new-project-sheet");
    expect(sheet).not.toBeNull();
    // Portaled to <body>, NOT inside the picker's tree.
    expect(el.contains(sheet)).toBe(false);
    expect(sheet!.closest(".picker-dialog-layer")).not.toBeNull();
    // The wording the operator approved at verify-human (2026-12-04): "Open <folder name>", the
    // full path under it.
    expect(sheet!.querySelector(".new-project-sheet-title")!.textContent).toBe(
      "Open brand-new",
    );
    expect(sheet!.querySelector(".new-project-sheet-path")!.textContent).toBe(
      NEW,
    );
    expect(adds()).toEqual([]);
    expect(onOpen).not.toHaveBeenCalled();
    // Focus starts on Open, so Enter opens on the defaults.
    expect(document.activeElement).toBe(q("new-project-open"));
  });

  it("Cancel writes nothing, adds no row and opens nothing", async () => {
    const { el, onOpen } = await pickUnlisted();
    await click("new-project-cancel");
    expect(q("new-project-sheet")).toBeNull();
    expect(adds()).toEqual([]);
    expect(onOpen).not.toHaveBeenCalled();
    expect(el.querySelectorAll("li.picker-recent-row")).toHaveLength(1);
  });

  it("Esc cancels, and does not reach a document-level Esc listener (the overlay's)", async () => {
    const { onOpen } = await pickUnlisted();
    let documentSawEsc = false;
    const spy = (e: KeyboardEvent) => {
      if (e.key === "Escape") documentSawEsc = true;
    };
    document.addEventListener("keydown", spy);
    try {
      await act(async () => {
        q("new-project-model")!.dispatchEvent(
          new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
        );
      });
      await settle();
    } finally {
      document.removeEventListener("keydown", spy);
    }
    expect(q("new-project-sheet")).toBeNull();
    expect(adds()).toEqual([]);
    expect(onOpen).not.toHaveBeenCalled();
    expect(documentSawEsc).toBe(false);
  });

  it("Open on the defaults sends a fresh row's settings and opens with the no-fire door", async () => {
    const { el, onOpen } = await pickUnlisted();
    await click("new-project-open");
    expect(adds()).toEqual([
      {
        cmd: "add_project",
        args: {
          path: NEW,
          initial: { agent: null, profile: null, model: null, driveMode: null },
        },
      },
    ]);
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(onOpen).toHaveBeenCalledWith(NEW, null, "no-fire", AGENT_CLAUDE);
    expect(q("new-project-sheet")).toBeNull();
    // The new record is folded into the list.
    expect(el.querySelectorAll("li.picker-recent-row")).toHaveLength(2);
  });

  it("Open sends what the sheet shows: a chosen model and drive mode", async () => {
    const { onOpen } = await pickUnlisted({ gateOn: true });
    await act(async () => {
      setNativeValue(q("new-project-model"), "  opus  ");
      setNativeValue(q("new-project-drive-mode"), "autopilot");
    });
    await click("new-project-open");
    expect(adds()[0].args).toEqual({
      path: NEW,
      initial: {
        agent: null,
        profile: null,
        model: "opus",
        driveMode: "autopilot",
      },
    });
    expect(onOpen).toHaveBeenCalledWith(NEW, null, "no-fire", AGENT_CLAUDE);
  });

  it("an agy pick hides profile, model and drive mode, sends them as null, and opens agy", async () => {
    const { onOpen } = await pickUnlisted({ gateOn: true });
    await act(async () => {
      setNativeValue(q("new-project-model"), "opus");
      setNativeValue(q("new-project-profile"), "work");
    });
    await act(async () => {
      setNativeValue(q("new-project-agent"), AGENT_AGY);
    });
    await settle();
    expect(q("new-project-profile")).toBeNull();
    expect(q("new-project-model")).toBeNull();
    expect(q("new-project-drive-mode")).toBeNull();
    await click("new-project-open");
    expect(adds()[0].args).toEqual({
      path: NEW,
      initial: {
        agent: AGENT_AGY,
        profile: null,
        model: null,
        driveMode: null,
      },
    });
    expect(onOpen).toHaveBeenCalledWith(NEW, null, "no-fire", AGENT_AGY);
  });

  it("only Claude Code available → no agent line", async () => {
    await pickUnlisted({ availability: { [AGENT_CLAUDE]: true } });
    expect(q("new-project-agent")).toBeNull();
    expect(q("new-project-profile")).not.toBeNull();
    expect(q("new-project-model")).not.toBeNull();
  });

  it("the form's implicit submission (what Enter in the model field triggers) opens", async () => {
    // ⚠️ jsdom performs no implicit submission on a real Enter keystroke, so this drives the
    // form's `requestSubmit()` with NO submitter, which is what the browser's implicit submission
    // does. The keystroke itself is the operator's check at verify-human (the agent cannot send
    // real keystrokes to the app).
    const { onOpen } = await pickUnlisted();
    await act(async () => {
      setNativeValue(q("new-project-model"), "sonnet");
    });
    await act(async () => {
      q<HTMLFormElement>("new-project-sheet")!.requestSubmit();
    });
    await settle();
    expect(adds()).toHaveLength(1);
    expect((adds()[0].args.initial as { model: string | null }).model).toBe(
      "sonnet",
    );
    expect(onOpen).toHaveBeenCalledTimes(1);
  });

  it("a rejected add keeps the sheet open with the error in it, and opens nothing", async () => {
    const { onOpen } = await pickUnlisted({
      addProject: () => {
        throw new Error("disk full");
      },
    });
    await click("new-project-open");
    expect(q("new-project-sheet")).not.toBeNull();
    expect(q("new-project-error")?.textContent).toContain("disk full");
    expect(onOpen).not.toHaveBeenCalled();
    // And it can be retried: Open is enabled again.
    expect(q<HTMLButtonElement>("new-project-open")!.disabled).toBe(false);
  });
});

describe("the sheet's drive-mode line follows the gate (arm 4's CALLER half)", () => {
  it("gate OFF: no drive-mode control in the DOM; gate ON: there is one", async () => {
    await pickUnlisted();
    expect(q("new-project-sheet")).not.toBeNull();
    expect(q("new-project-drive-mode")).toBeNull();
    expect(document.body.textContent).not.toContain("Drive mode");
    // Anti-vacuity, same mount: the broadcast turns the gate ON and the line appears.
    await setGate(true);
    expect(q("new-project-drive-mode")).not.toBeNull();
  });

  it("the drive-mode and profile selects list the shared options, unset first", async () => {
    await pickUnlisted({ gateOn: true });
    const options = (id: string) =>
      [...q<HTMLSelectElement>(id)!.options].map((o) => [o.value, o.text]);
    expect(options("new-project-drive-mode")).toEqual([
      ["", "None (skills will ask)"],
      ["stepping", "stepping"],
      ["orchestrated", "orchestrated"],
      ["autopilot", "autopilot"],
      ["fsd", "fsd"],
    ]);
    expect(options("new-project-profile")).toEqual([
      ["", "default"],
      ["work", "work"],
    ]);
  });

  it("a non-default profile removes the drive-mode line even with the gate ON", async () => {
    await pickUnlisted({ gateOn: true });
    expect(q("new-project-drive-mode")).not.toBeNull();
    await act(async () => {
      setNativeValue(q("new-project-profile"), "work");
    });
    await settle();
    expect(q("new-project-drive-mode")).toBeNull();
  });
});

describe('the sheet inside the "+" overlay (PickerOverlay)', () => {
  // Codified at verify-codify because the operator WAIVED the real-keystroke check (VH6): the
  // overlay dismisses on a DOCUMENT-level Esc, so an Esc meant for the sheet must not also close
  // the overlay behind it. The real `PickerOverlay` + real `ProjectPicker`, not a spy.
  it("Esc in the sheet closes only the sheet; the overlay stays open", async () => {
    const onDismiss = vi.fn();
    const onOpen = vi.fn();
    const el = await mountLive(
      <PickerOverlay onOpen={onOpen} onDismiss={onDismiss} />,
      (cmd) => {
        switch (cmd) {
          case "prune_missing_projects":
            return [];
          case "list_projects":
            return [];
          case "picker_announce_actions":
            return {};
          case "profiles_list":
            return [];
          case "plugin:dialog|open":
            return NEW;
          default:
            return undefined;
        }
      },
    );
    await act(async () => {
      el.querySelector<HTMLElement>(
        '[data-testid="picker-open-folder"]',
      )!.click();
    });
    await settle();
    expect(q("new-project-sheet")).not.toBeNull();
    await act(async () => {
      q("new-project-open")!.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      );
    });
    await settle();
    expect(q("new-project-sheet")).toBeNull();
    expect(onDismiss).not.toHaveBeenCalled();
    expect(el.querySelector('[data-testid="picker-overlay"]')).not.toBeNull();
    expect(adds()).toEqual([]);
    // Positive control: with the sheet gone, the same Esc DOES reach the overlay.
    await act(async () => {
      document.body.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      );
    });
    expect(onDismiss).toHaveBeenCalledTimes(1);
  });
});
