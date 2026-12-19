// @vitest-environment jsdom
//
// M21 WP3 — the CALLER of the snapshot publisher: the REAL app (`src/main.tsx`, jsdom + mocked
// Tauri IPC) mounts `useCompanionPublisher`, so with the link ON it publishes `workspaces` and
// `focus` by itself (here from the picker: no workspace open, the picker is the focus). The
// builders and the hook are `companion/__tests__/snapshotPublisher.test.tsx`.
import { afterAll, describe, expect, it } from "vitest";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { waitFor, q } from "./settingsHighlightHarness";

const published: { kind: string; body: unknown }[] = [];

mockWindows("main");
mockIPC(
  (cmd, args) => {
    switch (cmd) {
      case "prune_missing_projects":
        return [];
      case "list_projects":
        return [{ display_name: "PubProject", project_path: "/pub/p" }];
      case "picker_announce_actions":
        return {};
      case "profiles_list":
      case "profile_adoption_suggestions":
      case "remote_hosts":
        return [];
      case "companion_link_state":
        return {
          enabled: true,
          paired_label: "placeholder-phone",
          paired_at: 1,
          connected: true,
          listening: true,
          key_problem: null,
          key_waiting_for_unlock: false,
          last_error: null,
          persist_error: null,
          reset_reason: null,
          sheet_open: false,
          pairing: null,
        };
      case "companion_publish": {
        const a = args as { kind: string; body: unknown };
        published.push({ kind: a.kind, body: a.body });
        return null;
      }
      default:
        return null;
    }
  },
  { shouldMockEvents: true },
);
afterAll(() => clearMocks());

describe("App publishes the companion snapshot while the link is on", () => {
  it("boots on the picker and publishes workspaces (none) and focus (picker)", async () => {
    const root = document.createElement("div");
    root.id = "root";
    document.body.appendChild(root);
    await import("../main");
    await waitFor(() => q(".picker-recent-name"), "the picker");
    await waitFor(
      () => (published.some((p) => p.kind === "focus") ? true : null),
      "a focus publish",
    );
    expect(published.find((p) => p.kind === "workspaces")?.body).toEqual({
      items: [],
    });
    expect(published.find((p) => p.kind === "focus")?.body).toMatchObject({
      panel: "picker",
    });
  });
});
