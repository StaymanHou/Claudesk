// @vitest-environment jsdom
import { afterEach, expect, it, vi } from "vitest";
import { act } from "react";
import {
  mountWorkspace,
  MOUNTED_ID,
  settle,
  unmountWorkspace,
  type MountOptions,
} from "../../components/workspace/__tests__/liveWorkspace";
import { AGENT_AGY } from "../../state/agentCaps";
import { answerRequest, type LinkReply } from "../linkBridge";
import { commandsFor, resetCompanionStoreForTests } from "../companionStore";
import "../../test-support/cm6JsdomShims";

vi.mock(
  "../../components/workspace/XtermPane",
  async () =>
    (await import("../../components/workspace/__tests__/liveWorkspace"))
      .xtermPaneModule,
);
vi.mock(
  "../../state/useWorkflowFeaturesEnabled",
  async () =>
    (await import("../../components/workspace/__tests__/liveWorkspace"))
      .gateModule,
);

// `show_docs` with the REAL Workspace AND the REAL RightPanelHost: Workspace lists the command,
// RightPanelHost renders the tab and answers the request, each from its own call of the workflow
// funnel. This holds the three together: listed ⟺ the tab is in the DOM ⟺ the request succeeds.

const LISTS = {
  fs_tree: [],
  fs_index: [],
  git_changed_files: [],
  git_recent_commits: [],
  git_file_statuses: {},
  docs_list: [],
};

afterEach(async () => {
  await unmountWorkspace();
  resetCompanionStoreForTests();
});

it.each<[string, MountOptions, boolean]>([
  ["gate ON, default profile", { gate: true, profile: null }, true],
  ["gate OFF", { gate: false, profile: null }, false],
  ["gate ON, a non-default profile", { gate: true, profile: "neo" }, false],
  ["gate ON, an agy workspace", { gate: true, agent: AGENT_AGY }, false],
])("%s: listed, rendered and answered alike", async (_c, opts, has) => {
  const el = await mountWorkspace({ ...opts, ipcAnswers: LISTS });
  const tab = () => el.querySelector('[data-testid="panel-tab-docs"]');
  expect(tab() !== null, "the tab").toBe(has);
  expect(commandsFor(MOUNTED_ID).includes("show_docs"), "listed").toBe(has);
  expect(commandsFor(MOUNTED_ID), "every workspace has a Prompt").toContain(
    "show_prompt",
  );

  await act(async () =>
    el.querySelector<HTMLElement>('[data-testid="panel-tab-prompt"]')!.click(),
  );
  let res: LinkReply | null = null;
  await act(async () => {
    res = await answerRequest({
      type: "run_command",
      workspace_id: MOUNTED_ID,
      command: "show_docs",
    });
  });
  await settle();
  expect(res!.ok, "answered").toBe(has);
  if (has) expect(tab()?.getAttribute("aria-selected")).toBe("true");
  else expect(res!.error?.code).toBe("surface_absent");
});
