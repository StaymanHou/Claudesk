// A LIVE mount of the real `Workspace` under jsdom, for tests that need effects, events and
// clicks rather than the resting DOM (paydown 2026-09-23 WP7, I1 + H4). The resting-DOM
// questions stay with `renderToStaticMarkup` (`workspaceDriveModeRender.test.tsx`).
//
// ⚠️ Two children and one hook are replaced, and nothing else:
//   - `XtermPane`, because the terminal's own behaviour is not under test and xterm.js cannot
//     measure cells in jsdom. The stub exposes the handle `Workspace` calls and captures the props
//     `Workspace` passes, so a test can push a turn-start exactly as the real pane does.
//   - `RightPanelHost`, which is a separate surface with its own IPC.
//   - `useWorkflowFeaturesEnabled`, the gate SEAM. The OFF-invariant guard allows exactly one door to
//     the gate setting, so the harness sets the gate through the seam rather than answering the raw
//     command (the seam's own seeding is covered by its own tests).
// `Workspace` itself, its other hooks, and every other IPC call run for real against `mockIPC`.
//
// The IPC lifecycle lives here ONCE (`bootIpc` / `teardownIpc`), including the teardown order
// (unmount → settle → clearMocks) that an App-level test would otherwise copy and let drift.
// The pane stub records per WORKSPACE (`paneFor(id)`), so a tree with several workspaces never
// reads whichever pane rendered last.
//
// Each test file must register the three mocks itself (`vi.mock` is hoisted per file):
//   vi.mock("../XtermPane", async () => (await import("./liveWorkspace")).xtermPaneModule);
//   vi.mock("../RightPanelHost", async () => (await import("./liveWorkspace")).rightPanelModule);
//   vi.mock("../../../state/useWorkflowFeaturesEnabled", async () =>
//     (await import("./liveWorkspace")).gateModule);
import { AGENT_CLAUDE, type Agent } from "../../../state/agentCaps";
import { resetHostSubstrateStoreForTests } from "../../../state/useHostSubstrate";
import {
  act,
  forwardRef,
  useEffect,
  useImperativeHandle,
  type Ref,
} from "react";
import { createRoot, type Root } from "react-dom/client";
import { clearMocks, mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import type { TurnNavState } from "../turnMarkers";
import type { DocsNotice } from "../docs/remoteDocsCatchUp";
import type { TerminalScrollResult, TurnNavView } from "../XtermPane";
import type { SupervisorOrigin } from "../../../state/supervisor/turnOrigin";
import type { Workspace as WorkspaceModel } from "../../../state/workspace";
import type { WireLinkOverlay } from "../../../state/workspaceStatus";
import type {
  AutoResumeAction,
  OpenIntent,
} from "../../../state/predictAction";
import { takeSpawnArgs, type SpawnIntentRef } from "../../../cc/spawnArgs";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

export const AT_REST: TurnNavView = {
  canPrev: false,
  canNext: false,
  ordinal: 0,
  total: 0,
  origin: null,
  fullscreen: false,
};

/** The props the stub pane records: the callbacks `Workspace` hands the real pane. */
interface StubPaneProps {
  workspaceId?: string;
  /** M17 WP4 — what `Workspace` runs when the pane's spawn resolves. */
  onSessionId?: (sessionId: string) => void;
  onTurnNavChange?: (nav: TurnNavView) => void;
  onInputForwarded?: (chunk: string) => void;
  claimTurnOrigin?: () => SupervisorOrigin | null;
  /** M17 WP5 — what `Workspace` runs when the auto-resume fire withheld a remote command. */
  onAutoResumeWithheld?: (notice: string) => void;
  /** paydown-2026-11-27 WP8 — a refused or failed OSC 52 copy. */
  onCopyFailed?: (notice: string) => void;
  openIntent?: OpenIntent;
  pendingAction?: AutoResumeAction;
  spawnIntentRef?: SpawnIntentRef;
}

/** What one workspace's stub pane saw and what it will answer. */
export interface PaneRecord {
  steps: ("prev" | "next")[];
  /** Returned by `turnNavState()`, i.e. what the pane reports after a step. */
  navAfterStep: TurnNavView;
  props: null | StubPaneProps;
  /** How many times `Workspace` called `relaunch()` (a drive-mode apply's respawn). */
  relaunches: number;
  /**
   * The intent each relaunch's spawn sent, taken exactly as the real pane's spawn takes it
   * (`takeSpawnArgs`, which also clears the one-shot override).
   */
  spawnIntents: OpenIntent[];
  /** M21 WP4 — every `scroll(n)` the companion link asked of this pane. */
  scrolls: number[];
  /** How many times `Workspace` focused this pane. */
  focuses: number;
  /** What the next `scroll(n)` answers (default: the viewport moved). */
  scrollResult: TerminalScrollResult;
}

/** The workspace id `mountWorkspace` mounts. */
export const MOUNTED_ID = "ws-1";

/** Every stub pane's record, keyed by the `workspaceId` prop `Workspace` passes it. */
const panes = new Map<string, PaneRecord>();

function recordFor(workspaceId: string): PaneRecord {
  let rec = panes.get(workspaceId);
  if (!rec) {
    rec = {
      steps: [],
      navAfterStep: AT_REST,
      props: null,
      relaunches: 0,
      spawnIntents: [],
      scrolls: [],
      focuses: 0,
      scrollResult: { kind: "moved" },
    };
    panes.set(workspaceId, rec);
  }
  return rec;
}

/** The record of the pane `Workspace` rendered for `workspaceId`. Throws if none rendered. */
export function paneFor(workspaceId: string): PaneRecord {
  const rec = panes.get(workspaceId);
  if (!rec)
    throw new Error(`no stub pane rendered for workspace ${workspaceId}`);
  return rec;
}

/**
 * The single mounted workspace's pane (`MOUNTED_ID`), for `mountWorkspace` tests. It is the same
 * object `paneFor(MOUNTED_ID)` returns: `mountWorkspace` resets it and registers it before render.
 */
export const pane: PaneRecord = {
  steps: [],
  navAfterStep: AT_REST,
  props: null,
  relaunches: 0,
  spawnIntents: [],
  scrolls: [],
  focuses: 0,
  scrollResult: { kind: "moved" },
};

/** Set by `mountWorkspace`'s `detachedPane` option: the stub exposes no imperative handle. */
const paneHandle = { detached: false };

function XtermPaneStub(props: StubPaneProps, ref: Ref<unknown>) {
  const id = props.workspaceId ?? "(no workspaceId prop)";
  // In an effect, not during render: react-hooks rejects a render-time write to shared state.
  // The record is looked up by id at each use rather than held in a local, which the
  // react-hooks immutability rule would reject as a post-render mutation.
  useEffect(() => {
    recordFor(id).props = props;
  });
  useImperativeHandle(ref, () =>
    paneHandle.detached
      ? null
      : {
          focus() {
            recordFor(id).focuses += 1;
          },
          scroll(lines: number) {
            const rec = recordFor(id);
            rec.scrolls.push(lines);
            return rec.scrollResult;
          },
          refit() {},
          setFontSize() {},
          relaunch() {
            const rec = recordFor(id);
            rec.relaunches += 1;
            // The real relaunch spawns asynchronously, but nothing writes the override
            // between the call and the spawn, so taking it here reads the same value.
            // ⚠️ `isRelaunch = true` assumes the pane's FIRST spawn already committed, which holds
            // for every current consumer. A stub relaunch after a "failed" first spawn would get
            // `fire` where the real pane sends `reconnect`.
            const { intent } = takeSpawnArgs(
              "cc_spawn",
              "/stub",
              props.openIntent ?? "fire",
              props.spawnIntentRef,
              true,
            );
            if (intent) rec.spawnIntents.push(intent);
          },
          stepTurn(dir: "prev" | "next") {
            recordFor(id).steps.push(dir);
          },
          turnNavState: () => recordFor(id).navAfterStep,
        },
  );
  return <div data-testid="xterm-stub" />;
}

export const xtermPaneModule = { XtermPane: forwardRef(XtermPaneStub) };
export const gate = { enabled: false };
export const gateModule = { useWorkflowFeaturesEnabled: () => gate.enabled };

/** What the stubbed `RightPanelHost` was last rendered with (F-b: the profile it received). */
export const rightPanel = {
  props: null as null | RightPanelStubProps,
};

interface RightPanelStubProps {
  workspaceProfile?: string | null;
  /** M19 WP4 — the workspace agent handed to the right panel. */
  workspaceAgent?: Agent;
  /** M17 WP3 P4.verify-human.2 — the workspace's "not sent" toast setter, for the Prompt panel. */
  onInjectFailure?: (toast: string) => void;
  /** M17 WP6 — the workspace's notice for a chord on an absent surface. */
  onSurfaceUnavailable?: (notice: string) => void;
  /** M17 WP7 — the remote Docs panel's catch-up toast (`null` clears it). */
  onDocsNotice?: (notice: DocsNotice) => void;
  /** paydown-2026-11-27 WP8 — the second terminal's refused or failed OSC 52 copy. */
  onCopyFailed?: (notice: string) => void;
  /** App's registry of unsaved-doc counts, by workspace id. */
  registerDirtyProbe?: (id: string, probe: (() => number) | null) => void;
}

function RightPanelHostStub(props: RightPanelStubProps) {
  useEffect(() => {
    rightPanel.props = props;
  });
  return <div data-testid="right-panel-stub" />;
}

export const rightPanelModule = { RightPanelHost: RightPanelHostStub };

/** Every IPC call the mounted tree made, in order. */
export const ipcCalls: { cmd: string; args: Record<string, unknown> }[] = [];

/** A throw inside a DOM listener is swallowed under Vitest jsdom unless this is tapped. */
export const uncaught: unknown[] = [];
const onError = (e: ErrorEvent) => uncaught.push(e.error ?? e.message);

/**
 * Install the IPC mocks for one test: the call log, the listener-throw tap, the window and
 * `mockIPC` with events. `handler` answers each command; `null` for anything it does not know.
 * Pair every call with `teardownIpc`.
 */
export function bootIpc(
  handler: (cmd: string, args: Record<string, unknown>) => unknown,
) {
  panes.clear();
  ipcCalls.length = 0;
  uncaught.length = 0;
  window.addEventListener("error", onError);
  mockWindows("main");
  mockIPC(
    (cmd, args) => {
      const a = (args ?? {}) as Record<string, unknown>;
      ipcCalls.push({ cmd, args: a });
      return handler(cmd, a);
    },
    { shouldMockEvents: true },
  );
}

/**
 * Unmount `root`, then drop the mocks, in the ONE order that works: the listeners' unlisten runs
 * on a resolved promise, so it must land (the settle) before `clearMocks` removes the event
 * plumbing it calls into.
 */
export async function teardownIpc(r: Root | null, h: HTMLElement | null) {
  await act(async () => r?.unmount());
  await settle();
  h?.remove();
  window.removeEventListener("error", onError);
  // M18 WP4: the host-substrate store is module state; it must not leak into the next test.
  resetHostSubstrateStoreForTests();
  clearMocks();
}

export interface MountOptions {
  gate: boolean;
  storedDriveMode?: string | null;
  statusState?: "idle" | "running" | "unknown";
  /** M16.5 WP4 — the header dot's display state (the verify-human overlay), if any. */
  statusDisplayState?: "awaiting_input";
  /** M17 WP4 — the workspace's link overlay (a remote pane that is reconnecting). */
  statusLink?: WireLinkOverlay;
  /** F-b — the profile both `project_get_profile` and `cc_session_profile` answer with. */
  profile?: string | null;
  /** M19 WP4 — the workspace's agent (`Workspace.agent`; default: Claude Code). */
  agent?: Agent;
  /** Extra IPC answers by command name, for commands the harness does not otherwise stub. */
  ipcAnswers?: Record<string, unknown>;
  /**
   * M17 WP3 P4.verify-human.2 — commands whose IPC REJECTS, with the string a Rust
   * `Err(String)` would carry (e.g. `cc_inject` on a remote pane that never got ready).
   */
  ipcRejects?: Record<string, string>;
  /**
   * The stub pane exposes NO imperative handle, so `ccPaneRef.current` stays `null`: the state a
   * drive-mode apply must survive without leaving its one-shot spawn override behind.
   */
  detachedPane?: boolean;
  /** The workspace has no running session (its spawn has not resolved, or it ended). */
  noSession?: boolean;
  /** M17 WP4 — the workspace's project key (a remote `ssh://` key, say). Defaults to a local path. */
  projectPath?: string;
  /** M17 WP5 — the app's notice for this workspace (a failed Detach). */
  notice?: { text: string; seq: number };
  /** M18 WP4 — App's "open Settings" (the absent-host note's button), at a group (WP5). */
  onOpenSettings?: (group?: string) => void;
}

let root: Root | null = null;
let host: HTMLDivElement | null = null;

export async function mountWorkspace(opts: MountOptions) {
  if (root)
    throw new Error(
      "mountWorkspace: a previous mount is still live (missing unmountWorkspace?)",
    );
  const { Workspace } = await import("../Workspace");
  rightPanel.props = null;
  gate.enabled = opts.gate;
  bootIpc((cmd) => {
    // A per-test answer wins over the defaults below (paydown-2026-11-08 WP5: a test needs to
    // set what `picker_announce_actions` returns).
    if (opts.ipcRejects && cmd in opts.ipcRejects) throw opts.ipcRejects[cmd];
    if (opts.ipcAnswers && cmd in opts.ipcAnswers) return opts.ipcAnswers[cmd];
    if (cmd === "project_get_default_drive_mode")
      return opts.storedDriveMode ?? null;
    if (cmd === "picker_announce_actions") return {};
    if (cmd === "project_get_profile" || cmd === "cc_session_profile")
      return opts.profile ?? null;
    return null;
  });
  pane.steps = [];
  pane.navAfterStep = AT_REST;
  pane.props = null;
  pane.relaunches = 0;
  pane.spawnIntents = [];
  pane.scrolls = [];
  pane.scrollResult = { kind: "moved" };
  paneHandle.detached = opts.detachedPane ?? false;
  panes.set(MOUNTED_ID, pane);
  const model = {
    id: MOUNTED_ID,
    project_path: opts.projectPath ?? "/tmp/scratch/scratch-a",
    cc_session_id: opts.noSession ? null : "cc-1",
    display_name: "scratch-a",
    pending_action: null,
    open_intent: "fire",
    agent: opts.agent ?? AGENT_CLAUDE,
  } as WorkspaceModel;
  host = document.createElement("div");
  document.body.appendChild(host);
  root = createRoot(host);
  await act(async () =>
    root!.render(
      <Workspace
        workspace={model}
        visible
        statusState={opts.statusState ?? "idle"}
        statusDisplayState={opts.statusDisplayState}
        statusLink={opts.statusLink}
        notice={opts.notice}
        onOpenSettings={opts.onOpenSettings ?? (() => {})}
      />,
    ),
  );
  await settle();
  return host;
}

/** Let effects, IPC promises and event deliveries land. */
export async function settle() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 20));
  });
}

export async function unmountWorkspace() {
  await teardownIpc(root, host);
  root = null;
  host = null;
}

export async function click(el: Element | null | undefined) {
  if (!el) throw new Error("click target not found");
  await act(async () => {
    (el as HTMLElement).click();
  });
  await settle();
}

/** Push a turn-start from the pane, the way the real `XtermPane` does on every recorded turn. */
export async function pushTurnStart(
  nav: TurnNavState & Partial<TurnNavView>,
  workspaceId: string = MOUNTED_ID,
) {
  const cb = paneFor(workspaceId).props?.onTurnNavChange;
  if (!cb) throw new Error("Workspace passed no onTurnNavChange to the pane");
  await act(async () => cb({ origin: null, fullscreen: false, ...nav }));
}

/**
 * Turn attribution — push a turn start the way the real pane records one: it asks `Workspace`'s
 * `claimTurnOrigin` whether the supervisor started this turn, then reports the nav state with
 * whatever came back. ⚠️ The pane side of this contract (claim at the marker, one builder for push
 * and pull) is pinned structurally in `turnNavWiring.test.ts`; this helper drives the PARENT side.
 */
export async function pushClaimedTurnStart(
  nav: TurnNavState,
  workspaceId: string = MOUNTED_ID,
) {
  const p = paneFor(workspaceId);
  const claim = p.props?.claimTurnOrigin;
  if (!claim)
    throw new Error("Workspace passed no claimTurnOrigin to the pane");
  const cb = p.props?.onTurnNavChange;
  if (!cb) throw new Error("Workspace passed no onTurnNavChange to the pane");
  await act(async () => cb({ ...nav, fullscreen: false, origin: claim() }));
}

/** Forward a chunk from the pane, as the real pane does for every `onData`. */
export async function forwardInput(
  chunk: string,
  workspaceId: string = MOUNTED_ID,
) {
  const cb = paneFor(workspaceId).props?.onInputForwarded;
  if (!cb) throw new Error("Workspace passed no onInputForwarded to the pane");
  await act(async () => cb(chunk));
}
