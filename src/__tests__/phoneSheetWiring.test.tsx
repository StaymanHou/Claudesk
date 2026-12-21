// @vitest-environment jsdom
//
// M21 WP3 — the CALLER half of the Phone sheet: the REAL app (`src/main.tsx`, jsdom + mocked
// Tauri IPC, the `appBoot.test.tsx` pattern) opens it from ⌘⇧M and from Claudesk → Pair Phone…
// (the native menu's `menu` event). The sheet's own states are `companion/__tests__`.
import { afterAll, describe, expect, it } from "vitest";
import { act } from "react";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import { waitFor, q } from "./settingsHighlightHarness";

const commands: string[] = [];

mockWindows("main");
mockIPC(
  (cmd) => {
    commands.push(cmd);
    switch (cmd) {
      case "prune_missing_projects":
        return [];
      case "list_projects":
        return [{ display_name: "PhoneProject", project_path: "/phone/p" }];
      case "picker_announce_actions":
        return {};
      case "profiles_list":
      case "profile_adoption_suggestions":
      case "remote_hosts":
        return [];
      case "companion_link_state":
        return {
          enabled: false,
          paired_label: "placeholder-phone",
          paired_at: 1,
          connected: false,
          listening: false,
          key_problem: null,
          key_waiting_for_unlock: false,
          last_error: null,
          persist_error: null,
          reset_reason: null,
          sheet_open: false,
          pairing: null,
        };
      default:
        return null;
    }
  },
  { shouldMockEvents: true },
);
afterAll(() => clearMocks());

const sheet = () => q('[data-testid="phone-sheet"]');

async function key(init: KeyboardEventInit) {
  await act(async () => {
    document.dispatchEvent(
      new KeyboardEvent("keydown", {
        bubbles: true,
        cancelable: true,
        ...init,
      }),
    );
  });
}

async function closeSheet() {
  await act(async () => q('[data-testid="phone-sheet-close"]')!.click());
  await waitFor(() => (sheet() === null ? true : null), "the sheet to close");
}

describe("App opens the Phone sheet", () => {
  it("boots, then ⌘⇧M opens it (and ⌘M without Shift does not)", async () => {
    const root = document.createElement("div");
    root.id = "root";
    document.body.appendChild(root);
    await import("../main");
    await waitFor(() => q(".picker-recent-name"), "the picker");

    await key({ key: "m", metaKey: true, shiftKey: false });
    expect(sheet()).toBeNull();

    await key({ key: "M", metaKey: true, shiftKey: true });
    const s = await waitFor(sheet, "the sheet from ⌘⇧M");
    // It shows the live link state App read once: link off, a phone paired.
    expect(s.dataset.mode).toBe("off");
    expect(commands).toContain("companion_link_state");
    await closeSheet();
    expect(commands).toContain("companion_pairing_close");
  });

  it("Claudesk → Pair Phone… (the menu event) opens it", async () => {
    expect(sheet()).toBeNull();
    await act(async () => {
      await emit("menu", "app.pairPhone");
    });
    await waitFor(sheet, "the sheet from the menu");
    await closeSheet();
  });

  it("stacked over Settings, one Esc closes the SHEET and leaves Settings open (review CRITICAL)", async () => {
    expect(sheet()).toBeNull();
    await key({ key: ",", metaKey: true, shiftKey: false });
    await waitFor(() => q('[data-testid="settings-panel"]'), "Settings");
    await key({ key: "M", metaKey: true, shiftKey: true });
    await waitFor(sheet, "the sheet over Settings");
    await key({ key: "Escape", metaKey: false, shiftKey: false });
    await waitFor(() => (sheet() === null ? true : null), "the sheet to close");
    expect(q('[data-testid="settings-panel"]')).not.toBeNull();
    // ⚠️ Not asserted here: a SECOND Esc closing Settings. In this jsdom boot a document-level Esc
    // does not close Settings even with no sheet ever opened (a throwaway control, 2026-12-19), so
    // that step would test the harness, not the sheet.
  });

  it("M21 WP5: the backend's live link-state event reaches the sheet's Trusted networks section, and Trust calls the command", async () => {
    // Close whatever the previous test left open (Settings).
    await key({ key: "Escape", metaKey: false, shiftKey: false });
    // The backend pushes a new state (link on, paired, on an untrusted network) on its own
    // event channel, as `LinkController`'s `emit` does after every change.
    await act(async () => {
      await emit("companion-link-state", {
        enabled: true,
        paired_label: "placeholder-phone",
        paired_at: 1,
        connected: false,
        listening: true,
        key_problem: null,
        key_waiting_for_unlock: false,
        last_error: null,
        persist_error: null,
        reset_reason: null,
        sheet_open: false,
        pairing: null,
        wifi_listening: false,
        tailnet_missing: false,
        network: {
          id: "a".repeat(64),
          label: "",
          subnet: "192.0.2.0/24",
          trusted: false,
          stored: false,
          temporary: false,
        },
        networks: [],
      });
    });
    await act(async () => {
      await emit("menu", "app.pairPhone");
    });
    const s = await waitFor(sheet, "the sheet from the menu");
    expect(s.dataset.mode).toBe("paired");
    const trust = await waitFor(
      () =>
        q(
          '[data-testid="phone-sheet-network-trust"]',
        ) as HTMLInputElement | null,
      "the Trusted networks section",
    );
    expect(q('[data-testid="phone-sheet-network-trust-temp"]')).not.toBeNull();
    const before = commands.length;
    await act(async () => trust.click());
    await waitFor(
      () =>
        commands.slice(before).includes("companion_network_trust")
          ? true
          : null,
      "the Trust command",
    );
    await closeSheet();
  });
});
