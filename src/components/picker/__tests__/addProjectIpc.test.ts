// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { clearMocks, mockIPC } from "@tauri-apps/api/mocks";
import { addProject, type InitialSettings } from "../addProjectIpc";

// M20 WP1 — the typed `add_project` wrapper. The backend's insert-only rule is pinned in Rust
// (`config_store::tests::initial_*`); this pins the WIRE the wrapper sends: the command name,
// `path`, and `initial` as an explicit `null` when omitted (so an Open Folder… re-pick can never
// carry stale settings) or passed through verbatim when given.

afterEach(() => clearMocks());

function capture(): { cmd: string; args: unknown }[] {
  const calls: { cmd: string; args: unknown }[] = [];
  mockIPC((cmd, args) => {
    calls.push({ cmd, args });
    return { project_path: "/p", last_opened_at: 1 };
  });
  return calls;
}

describe("addProject", () => {
  it("sends initial: null when no settings are given", async () => {
    const calls = capture();
    const rec = await addProject("/p");
    expect(calls).toEqual([
      { cmd: "add_project", args: { path: "/p", initial: null } },
    ]);
    expect(rec).toEqual({ project_path: "/p", last_opened_at: 1 });
  });

  it("passes the sheet's settings through unchanged, camelCase", async () => {
    const calls = capture();
    const initial: InitialSettings = {
      agent: null,
      profile: "work",
      model: "opus",
      driveMode: "autopilot",
    };
    await addProject("/p", initial);
    expect(calls).toEqual([
      { cmd: "add_project", args: { path: "/p", initial } },
    ]);
  });
});
