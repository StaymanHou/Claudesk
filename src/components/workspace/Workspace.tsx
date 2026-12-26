// WP5 — Workspace: one project's pane. 50/50 horizontal split.
//
// Left half: the xterm.js terminal — a real PTY-backed CC session as of WP7.
// Right half: the RightPanelHost (WP5) — owns the Editor↔Diff(↔terminal) panels,
// the panel-select hotkeys (⌘⇧E/D/T), and the external-Sublime launch icon buttons
// (in the panel tab row, WP8).
// (Before WP5 the right half was an inline segmented toggle living in this file.)
//
// CRITICAL invariant (CLAUDE.md "All workspaces stay mounted"): this component
// is NEVER unmounted to switch the center stage. When not focused it stays mounted
// (xterm + PTY connection persist) but is pushed OFF-VIEWPORT (`left:-99999px`),
// NOT hidden with `display:none`. Two reasons, both load-bearing for M4 WP3's live
// filmstrip mirror (WP4 thumbnail-probe findings):
//   1. Off-viewport keeps the element laid out with real dimensions, so xterm's
//      FitAddon `fit()` still works (`display:none` → zero dims → `fit()` throws).
//   2. Off-viewport lets xterm's IntersectionObserver PAUSE the background
//      renderer for free (~5ms/frame saved) while the buffer still updates via
//      `write()` — so the filmstrip can read a current `serializeAsHTML()` snapshot
//      from the paused-renderer buffer (WP3 P3). `display:none` would also pause
//      rendering but breaks fit + can't be serialized into a sized tile.
// The `visible` prop drives that toggle, and is forwarded to RightPanelHost to gate
// panel liveness + the capture-phase hotkey (only the focused workspace's host reacts).

import {
  Fragment,
  useCallback,
  useEffect,
  useReducer,
  useRef,
  useState,
} from "react";
import type { DocsNotice } from "./docs/remoteDocsCatchUp";
import { invoke } from "@tauri-apps/api/core";
import type {
  Workspace as WorkspaceModel,
  WorkspaceNotice,
} from "../../state/workspace";
import { XtermPane, type XtermPaneHandle } from "./XtermPane";
import { RightPanelHost } from "./RightPanelHost";
import { WorkspaceStatusIndicator } from "./WorkspaceStatusIndicator";
import type {
  WireLinkOverlay,
  WireWorkspaceState,
} from "../../state/workspaceStatus";
import { deriveFocusHalf, type FocusHalf } from "./focusHalf";
import {
  commandsFor,
  companionCommands,
  companionSurfaceFor,
  dropWorkspace,
  noteFocus,
  setWorkspaceCommands,
} from "../../companion/companionStore";
import {
  registerWorkspaceTargets,
  type Refusal,
  type HeaderCommand,
} from "../../companion/companionTargets";
import { sendTerminalBytes, sendTerminalKeys } from "../../companion/keyBytes";
import { PHONE_SKILLS } from "../../companion/phoneSkills";
import { NOTHING_TO_SCROLL } from "../../companion/panelScroll";
import { deriveRightSurface } from "./rightSurface";
import {
  loadSplitState,
  saveSplitState,
  gridColumnsFor,
  cycleRatio,
  toggleCollapse,
  type SplitState,
} from "./splitWidth";
import {
  loadTerminalFontSize,
  saveTerminalFontSize,
  nextTerminalFontSize,
  terminalZoomForChord,
  DEFAULT_TERMINAL_FONT_PX,
} from "./terminalFontZoom";
// M12 WP3 Phase 5 — the third arm. Both surfaces are GATED (a workflow skill + a statement
// about `workflow-system/` state), unlike Phase 3.5's ungated `--continue` announcement.
import { workspaceDriveModeReadout } from "../../cc/workspaceDriveMode";
import {
  readyToRespawn,
  APPLY_PENDING_LABEL,
  queuedDriveModeTitle,
} from "./applyDriveMode";
import { useDriveModeApply } from "./useDriveModeApply";
import { DriveModeConfirm } from "./DriveModeConfirm";
import { DriveModeOptions } from "../settingOptions";
import {
  getProjectDefaultDriveMode,
  getSessionDriveMode,
  type DriveMode,
} from "../../cc/driveModeIpc";
import {
  actionFromAnnounced,
  isManualAnnounced,
  type AnnouncedAction,
} from "../../state/predictAction";
import { nextOpenIndicator } from "./sessionStartButton";
// M13 WP2 — the skill-button row. ⚠️ It ABSORBED the standalone `/session-start` button that
// used to live here: `/session-start` is a member of the row's fixed set, so keeping both would
// be two affordances for one skill (exactly the redundancy the WBS calls "the problem").
// `sessionStartButton.ts` still owns `nextOpenIndicator` and the never-auto-fire rationale.
import {
  fireSkillCommand,
  SKILL_BUTTONS,
  showSkillButtons,
} from "./skillButtons";
// 2026-11-03 — the `clear` button. ⚠️ UNGATED and not a `SKILL_BUTTONS` member (`/clear` is a
// stock CC command); it renders inside the row before `restore`, or alone when the row is absent.
import {
  CLEAR_COMMAND,
  CLEAR_LABEL,
  CLEAR_TESTID,
  CLEAR_TITLE,
  showClearButton,
} from "./clearButton";
// The Recycle operation: a sibling in the skill row, not a skill button (`recycleButton.ts`).
import type { InjectPurpose } from "./autoResumeFire";
import {
  RESTORE_COMMAND,
  recycleSession,
  waitForFreshSessionId,
} from "./recycleSession";
import { recycleInjectFailure } from "./injectFailure";
import { readRemoteOpenToast } from "./remoteHookWarning";
import { EMPTY_TOASTS, toastsReducer, type Toast } from "./workspaceToasts";
import { reconnectStripText } from "./reconnectStrip";
// M15 WP4 — the workflow supervisor's per-workspace host. ⚠️ `fanOut` is deliberately NOT wired
// here; see `useSupervisor`'s header for why the host must be per-workspace.
import { useSupervisor } from "../../state/supervisor/useSupervisor";
import { UnsentInputWatermark } from "../../state/supervisor/unsentInput";
import { SupervisorHeaderControl } from "./SupervisorHeaderControl";
import { supervisorTurnBadge } from "../../cc/workspaceSupervisor";
import {
  remoteAuthority,
  workspaceSurfaces,
} from "../../state/workspaceSurfaces";
import {
  getProjectSupervisorEnabled,
  setProjectSupervisorEnabled,
} from "../../cc/supervisorToggleIpc";
import { supervisorToggleAction } from "../../cc/supervisorToggleAction";
import { useWorkflowFeaturesEnabled } from "../../state/useWorkflowFeaturesEnabled";
import {
  isWorkflowApplicable,
  isWorkflowHostBlocked,
} from "../../state/workflowApplicable";
import { ABSENT_HOST_NOTE_TESTID, absentHostNote } from "./absentHostNote";
import { useWorkspaceProfile } from "../../state/useWorkspaceProfile";
import { useHostSubstrate } from "../../state/useHostSubstrate";
// The nav state the prev/next controls render from. ⚠️ The old `inertAfter` inert-state machine
// is DELETED; do not reintroduce it (`App.css`, above `.workspace-turn-nav-btn`, says why).
import type { TurnNavView } from "./XtermPane";
import { cancelOrigin, claimOrigin } from "../../state/supervisor/turnOrigin";
import { REMOTE_HOSTS_GROUP_ID } from "../../state/remoteHosts";
import {
  RECYCLE_LABEL,
  RECYCLE_TESTID,
  recycleTitle,
  showRecycleButton,
} from "./recycleButton";

/** What the phone is told when it sends a command this workspace does not have right now. */
const COMMAND_ABSENT: Record<HeaderCommand, string> = {
  clear: "This workspace has no clear button right now.",
  session_restore: "This workspace has no restore button right now.",
  remote_session:
    "This workspace has no running Claude Code session on this Mac.",
  product_vision: "Workflow commands are not available in this workspace.",
  session_start: "Workflow commands are not available in this workspace.",
};

/** Why both turn buttons are closed while Claude Code draws fullscreen (operator ruling R4). */
export const TURN_NAV_FULLSCREEN_TITLE =
  "Not available in Claude Code's fullscreen view, which keeps no scrollback to jump through. Scroll with the mouse wheel instead.";

interface WorkspaceProps {
  /**
   * M18 WP4 — open the Settings panel (the absent-host note's button). M18 WP5 (5.2b): at a group
   * (the note opens Remote hosts). Required, so a dropped prop is a type error rather than a
   * button that silently vanishes.
   */
  onOpenSettings: (group?: string) => void;
  workspace: WorkspaceModel;
  visible: boolean;
  /** Store the backend CC session id once cc_spawn resolves (WP7). */
  onSessionId?: (workspaceId: string, ccSessionId: string) => void;
  /** QoL-WP1 — register this workspace's unsaved-doc probe with App's close guard. */
  registerDirtyProbe?: (
    workspaceId: string,
    probe: (() => number) | null,
  ) => void;
  /**
   * Live CC state from the `workspace-status` hook channel (M3 WP6). Defaults to
   * `"unknown"` — the honest no-data state before any hook event arrives. Phase 2
   * feeds the live value from the app-level subscription.
   */
  statusState?: WireWorkspaceState;
  /**
   * What the header status DOT shows (M16.5 WP4) — `statusState` plus the verify-human
   * overlay. Defaults to `statusState`. ⚠️ Only the indicator reads it: the respawn wait
   * and `readyToRespawn` keep `statusState`, since a verify-human pause has nothing in
   * flight (operator ruling Q1, "color only").
   */
  statusDisplayState?: WireWorkspaceState;
  /** Last prompt/message snippet for the indicator tooltip (M3 WP6). */
  statusSnippet?: string;
  /**
   * M17 WP4 — this REMOTE workspace's link overlay, while its terminal is not attached. Drives
   * the header dot's dimmed + glyph look and the pane's "keys are not sent" strip (AC-7). Display
   * only: no guard reads it.
   */
  statusLink?: WireLinkOverlay;
  /**
   * M17 WP5 — a notice the app has for this workspace (a failed Detach: the tile stays, so the
   * operator meets it here). Shown in the workspace toast each time its `seq` changes.
   */
  notice?: WorkspaceNotice;
}

export function Workspace({
  onOpenSettings,
  workspace,
  visible,
  onSessionId,
  registerDirtyProbe,
  statusState = "unknown",
  statusDisplayState,
  statusSnippet,
  statusLink,
  notice,
}: WorkspaceProps) {
  // M4 WP4b — which half (left CC terminal / right panel) holds keyboard focus, so the
  // CSS can paint a #6ea8ff accent on it. Capture-phase focusin/focusout on this
  // workspace's root keeps the read scoped to THIS workspace (no document-level
  // listener that every workspace would re-handle). Only the visible/center-stage
  // workspace indicates: backgrounds are off-viewport + unfocusable, and clearing to
  // "none" on hide prevents a stale accent if a workspace is demoted while focused.
  const rootRef = useRef<HTMLDivElement>(null);
  const [focusHalf, setFocusHalf] = useState<FocusHalf>("none");
  // The workspace's notices (`workspaceToasts.ts`, paydown-2026-11-27 WP8). Scoped to THIS
  // workspace, like `.drivemode-confirm`, because backgrounded workspaces stay mounted. Each notice
  // is its own row with its own kind: `error` (a refused injection, the remote hook-install
  // warning, a failed Detach, a refused copy) renders red as an `alert`; `info` (the remote open
  // notice, an auto-resume withheld notice, an absent surface, the Docs catch-up's progress)
  // renders neutral as a `status`. Rows no longer replace each other; each has its own ×.
  // ⚠️ Every write goes through `toastsReducer`, the one funnel; never add a second toast state.
  const [toastState, dispatchToast] = useReducer(toastsReducer, EMPTY_TOASTS);
  const showError = useCallback(
    (text: string) => dispatchToast({ type: "push", text, kind: "error" }),
    [],
  );
  const showInfoNotice = useCallback(
    (text: string) => dispatchToast({ type: "push", text, kind: "info" }),
    [],
  );
  // The remote Docs panel's catch-up toast: "checking…", then the result. It owns only its own
  // row (the WP7 review MAJOR): a new docs notice replaces that row, and `null` clears only it.
  const showDocsNotice = useCallback(
    (notice: DocsNotice) => dispatchToast({ type: "docs", notice }),
    [],
  );
  // M17 WP5 — an app notice for this workspace (a failed Detach) joins the list, once per new
  // `seq`. Adjusted during render (React's "a prop changed" pattern), not in an effect.
  const [noticeSeq, setNoticeSeq] = useState(0);
  if (notice !== undefined && notice.seq !== noticeSeq) {
    setNoticeSeq(notice.seq);
    // M17 WP6 — an absent-launcher notice from the native menu is informational; a failed Detach
    // (no `kind`) stays an error.
    dispatchToast({
      type: "push",
      text: notice.text,
      kind: notice.kind ?? "error",
    });
  }

  // ── M12 WP3 Phase 5 — the third arm ──────────────────────────────────────────────
  //
  // The gate seam. Read the HOOK, never the raw command or the one-shot wrapper: a one-shot
  // read never re-syncs on the broadcast, which is a defect that actually shipped in M10.9 WP3.
  // F-b ruling 4 — the gate is PER WORKSPACE: a non-default profile has no workflow layer.
  // `workspaceProfile` is the one input every workflow surface below reads through
  // `isWorkflowApplicable` (once, as `workflowEnabled`); `RightPanelHost` shares it.
  const workspaceProfile = useWorkspaceProfile(
    workspace.project_path,
    workspace.cc_session_id,
  );
  // M19 WP4 — the agent CLI this workspace runs, carried from the row at open time: the second
  // input of the kind funnel (`workspaceSurfaces`) and the fourth of the workflow funnel.
  const workspaceAgent = workspace.agent;
  // M21 WP3 — this workspace's id, for the companion store (stable for the component's life).
  const workspaceId = workspace.id;
  // M18 WP4 — the funnel's THIRD input: where this workspace's session runs. `"local"` for a local
  // workspace (no IPC); a remote one reads its host's substrate (no workflow system there, or not
  // yet known → every workflow surface below is absent, and the absent-host note shows instead).
  const workspaceHost = useHostSubstrate(workspace.project_path);
  // M17 WP6 — the workspace-KIND funnel (`state/workspaceSurfaces.ts`), BESIDE the gate below and
  // never inside it. On a remote workspace the supervisor (it reads the local WIP + transcript) and
  // the turn-marker jump (it reads xterm's buffer, empty under tmux) are absent.
  const surfaces = workspaceSurfaces(workspace.project_path, workspaceAgent);
  // ONE read of the gate for every use below (the skill row, the absent-host note, Recycle): three
  // inline hook calls seeded and listened three times, and their copies could briefly disagree.
  const workflowGate = useWorkflowFeaturesEnabled();
  const workflowEnabled = isWorkflowApplicable(
    workflowGate,
    workspaceProfile,
    workspaceHost,
    workspaceAgent,
  );
  // M18 WP4 (D8) — the absent-host note: the workflow layer WOULD apply here but this remote
  // workspace's host does not have it (or did not answer). Absent with the gate OFF (arm 5).
  const hostNote = absentHostNote({
    hostBlocked: isWorkflowHostBlocked(
      workflowGate,
      workspaceProfile,
      workspaceHost,
      workspaceAgent,
    ),
    host: workspaceHost,
    authority: remoteAuthority(workspace.project_path),
  });
  // What this workspace WOULD fire if reopened now. Re-read on every `visible` edge rather than
  // once on mount, because the whole point is to reflect a flag the ⏸ may have set *since* —
  // and workspaces stay mounted forever (the standing invariant), so a mount-only read would go
  // stale for the entire life of the app.
  const [announcedNextOpen, setAnnouncedNextOpen] = useState<string | null>(
    null,
  );
  // ⚠️ The gate-off / hidden case is DERIVED AT RENDER, not stored via a `setState` in the
  // effect. Two reasons, and the first is a hard error rather than a preference:
  //   1. Calling the setter synchronously inside the effect is a cascading render, which
  //      eslint's `react-hooks` rule rejects outright as an ERROR (it caught this — the first
  //      draft cleared the label in the effect's gate-off branch).
  //   2. M11's lesson: reconciling a surface that just became unavailable must be a
  //      render-time derivation, so it is never rendered for even one frame. A state write
  //      would let a stale label survive until the next commit.
  const nextOpen = workflowEnabled && visible ? announcedNextOpen : null;

  // ── M13.5 WP4 P2 — the drive-mode readout ────────────────────────────────────────
  //
  // TWO values, because they can disagree and the disagreement is the feature: `stored` is what
  // the NEXT spawn will use (`projects.json`); `running` is what this live session actually
  // spawned under (P1's retained value). A live process's env is fixed, so a mid-session change
  // reaches the first and not the second.
  //
  // `stored` and the whole apply chain live in `useDriveModeApply`; `running` stays here, read by
  // the reveal effect below.
  const ccPaneRef = useRef<XtermPaneHandle>(null);
  const {
    storedDriveMode,
    setStoredDriveMode,
    storedDriveModeRef,
    pendingDriveMode,
    respawnWanted,
    chooseDriveMode: stageDriveMode,
    resolveDriveMode,
    spawnIntentRef,
  } = useDriveModeApply({
    projectPath: workspace.project_path,
    workflowEnabled,
    statusState,
    sessionLive: workspace.cc_session_id !== null,
    ccPaneRef,
  });
  const [runningDriveMode, setRunningDriveMode] = useState<DriveMode | null>(
    null,
  );
  // ── M14 WP0 Phase 2 — the per-workspace supervisor toggle ────────────────────────
  //
  // ⚠️ `null` = NOT LOADED YET, and it is a distinct state from `false`. The ruled default is ON,
  // so the supervisor treats anything that is not an explicit `false` as enabled — a `false`
  // initial value would silently suppress every fire during the window before `projects.json` is
  // read, which is the "feature silently never fires" shape this milestone keeps hitting.
  const [supervisorEnabled, setSupervisorEnabled] = useState<boolean | null>(
    null,
  );
  // ⚠️ DERIVED AT RENDER, same rule as `nextOpen` above and for the same two reasons — the
  // gate-off branch must not be a `setState` (eslint `react-hooks` rejects the cascading render
  // as an ERROR), and a gated surface must never render for even one frame after the gate
  // closes. `workspaceDriveModeReadout` returns `null` when the gate is off, so the gate
  // decision lives in ONE place and this render simply follows the data.
  // M14 WP0 — same derive-at-render rule as `driveModeReadout` below, and the same gate argument,
  // so the toggle and the mode readout appear and disappear together.
  // ⚠️ `?? true` collapses the not-yet-loaded `null` to the ruled default so the control never
  // renders a third, meaningless state while the read is in flight.
  // M14 WP0 Phase 3 (D-5) — the SUPPRESSED state must reach render, so it is mirrored into
  // state beside the ref.
  //
  // ⚠️ **THE REF STAYS THE AUTHORITY FOR `fireOne`; THIS IS ONLY A RENDER SIGNAL.** React state
  // can be one commit stale at the moment the irreversible injection happens, so the supervisor
  // keeps reading the live ref (`hasUnsentInput` below). The two are deliberately not merged.
  //
  // ⚠️ **The callback fires on TRANSITIONS ONLY** — `push()` runs on every keystroke, and a
  // `setState` there would re-render a component hosting a live xterm on every character. The
  // watermark's own `set()` compares before notifying, so characters 2..n cost nothing.
  const [unsentInput, setUnsentInput] = useState(false);
  const unsentInputRef = useRef<UnsentInputWatermark | null>(null);
  if (unsentInputRef.current === null)
    unsentInputRef.current = new UnsentInputWatermark(setUnsentInput);

  // The badge, its activity popover, the hint clock and the relaunch seed live in
  // `SupervisorHeaderControl`; the toggle's value, its ref and the unsent-input watermark stay
  // here because `useSupervisor` reads them at fire time.

  // M13.5 WP3 — the turn-navigation state the prev/next controls render from (AC-4 + AC-5).
  //
  // ⚠️ THIS IS STATE, NOT A REF, and that is the whole point of the re-plan. The previous design
  // kept only a post-hoc `jumpInert` boolean because "the marker list lives in a ref inside
  // XtermPane, so this component cannot know the count until it asks". That reasoning produced an
  // affordance that could only learn it was wrong AFTER a dead click — and then lied until the
  // next successful one. `XtermPane` now PUSHES the nav state on every turn-start
  // (`onTurnNavChange`), and each click handler re-reads it (`turnNavState()`) right after its
  // step, so the count is known BEFORE the click and the controls can be honestly `disabled`
  // instead of dimmed-after-the-fact. It also pushes when Claude Code enters or leaves its
  // fullscreen view, where both ends are closed and the titles say why (R4).
  const [turnNav, setTurnNav] = useState<TurnNavView>({
    canPrev: false,
    canNext: false,
    ordinal: 0,
    total: 0,
    origin: null,
    fullscreen: false,
  });

  // The turn-nav `⚙` attribution. Its own gated derivation, so it cannot show with workflow
  // features OFF even though the turn readout beside it is ungated.
  const turnSupervisorMark = supervisorTurnBadge(
    workflowEnabled && visible,
    turnNav.origin,
  );
  const driveModeReadout = workspaceDriveModeReadout(
    storedDriveMode,
    runningDriveMode,
    workflowEnabled && visible,
    workspace.cc_session_id !== null,
  );
  useEffect(() => {
    // Fetch-only, like the indicator effect below. Re-read on every `visible` edge: workspaces
    // stay mounted forever (the standing invariant), so a mount-only read would go stale for
    // the app's whole life — and the picker can change this value while the workspace is open.
    // ⚠️ The drive mode ALSO re-syncs on its broadcast (its broadcast listener); the supervisor
    // toggle has no broadcast, so for it this refresh-on-reveal is the only re-read from disk.
    if (!workflowEnabled || !visible) return;
    let cancelled = false;
    const sid = workspace.cc_session_id;
    // ⚠️ `.catch` on BOTH, mandatory: an unhandled Tauri rejection vanishes silently (the WP6
    // picker MAJOR). `cc_drive_mode` genuinely rejects on an unknown session id, which is a
    // reachable state here — a workspace whose CC died still renders.
    void getProjectDefaultDriveMode(workspace.project_path)
      .then((m) => {
        if (!cancelled) setStoredDriveMode(m);
      })
      .catch((e) => {
        console.warn("drive-mode readout: stored read failed", e);
        if (!cancelled) setStoredDriveMode(null);
      });
    // M14 WP0 — the supervisor toggle rides the SAME effect: one read per workspace reveal, same
    // refresh-on-reveal reasoning. ⚠️ This reveal read and the toggle's own write are the ONLY
    // refreshes the value gets — the supervisor reads the ref every turn, but the ref is only as
    // fresh as this. Complete today because the toggle has no other writer; see
    // `supervisorToggleIpc.ts`. ⚠️ The failure arm sets `true`, NOT `null`: a failed read must
    // not leave the toggle looking unloaded forever, and the ruled default is ON. The helper
    // already degrades to `true`, so this `.catch` is the belt to its braces.
    // M17 WP6 — no supervisor on a remote workspace, so nothing to read for it.
    if (surfaces.supervisor)
      void getProjectSupervisorEnabled(workspace.project_path)
        .then((on) => {
          if (!cancelled) setSupervisorEnabled(on);
        })
        .catch((e) => {
          console.warn("supervisor toggle: read failed, defaulting to ON", e);
          if (!cancelled) setSupervisorEnabled(true);
        });
    // ⚠️ NO `setState` on the no-session branch — the effect only FETCHES, and declines to
    // when there is nothing to fetch. `sessionLive` already collapses that case at the
    // derivation above (a dead session cannot be stale), so clearing state here would be a
    // cascading render that eslint's `react-hooks` rule rejects as an ERROR — which it did,
    // catching exactly this on the first run. Same rule the `nextOpen` block above documents.
    if (sid !== null) {
      void getSessionDriveMode(sid)
        .then((m) => {
          if (!cancelled) setRunningDriveMode(m);
        })
        .catch((e) => {
          console.warn("drive-mode readout: running read failed", e);
          if (!cancelled) setRunningDriveMode(null);
        });
    }
    return () => {
      cancelled = true;
    };
  }, [
    workflowEnabled,
    visible,
    workspace.project_path,
    workspace.cc_session_id,
    setStoredDriveMode,
    surfaces.supervisor,
  ]);

  // ── M13.5 WP4 — the selector ───────────────────────────────────────────────────────
  const [editingDriveMode, setEditingDriveMode] = useState(false);
  const driveModeSelectRef = useRef<HTMLSelectElement>(null);
  // M14 WP0 — same ref-mirroring reason: `useSupervisor`'s turn-end callback is registered once,
  // and the operator flips this toggle precisely WHILE the supervisor is misbehaving. A captured
  // value would keep firing for the rest of the session. The ref is refilled from the reveal read
  // and the toggle's own write above, nothing else.
  const supervisorEnabledRef = useRef<boolean | null>(null);
  useEffect(() => {
    supervisorEnabledRef.current = supervisorEnabled;
  }, [supervisorEnabled]);

  // Focus the select on entering edit mode, so it is immediately usable.
  useEffect(() => {
    if (editingDriveMode) driveModeSelectRef.current?.focus();
  }, [editingDriveMode]);

  // Closing the editor is this header's concern; staging the pick is the hook's.
  const chooseDriveMode = (next: DriveMode | null) => {
    setEditingDriveMode(false);
    stageDriveMode(next);
  };

  useEffect(() => {
    // No `setState` on this path — the derivation above already hides the surface. The effect
    // only FETCHES, and simply declines to when there is nothing to show.
    if (!workflowEnabled || !visible) return;
    let cancelled = false;
    // Reuses the picker's batched command — one call returning every project's resolved action,
    // so this adds no per-workspace IPC shape. ⚠️ `.catch` is mandatory: an unhandled Tauri
    // rejection vanishes silently (the WP6 picker MAJOR), and this surface failing quietly is
    // exactly the write-only problem it exists to fix.
    invoke<Record<string, AnnouncedAction>>("picker_announce_actions")
      .then((map) => {
        if (cancelled) return;
        const announced = map[workspace.project_path];
        // ⚠️ Mapped through `actionFromAnnounced`, the purpose-built seam — NOT by rebuilding
        // synthetic signals and re-running the predictor over them.
        //
        // This used to call `predictAction({ uncleanFlag: announced === "continue",
        // sessionMdPresent: announced === "restore" })`, whose comment claimed it derived the
        // action "from the SIGNALS via the real predictor". It did not: the command had
        // already resolved the arm, and those booleans were reconstructed FROM its answer, so
        // the predictor was re-deciding a question using inputs invented from its own output.
        // It happened to agree only because the two-signal precedence puts `continue` first —
        // an accident of ordering, not a guarantee, and a third arm would break it silently.
        // (`SURFACE-2026-08-05-QUALITY-WP3-INDICATOR-BYPASSES-THE-WIRE-SEAM`.)
        setAnnouncedNextOpen(
          nextOpenIndicator({
            workflowEnabled: true,
            action: actionFromAnnounced(announced),
            // paydown-2026-11-08 WP5 — an untrusted folder's restore will not be typed for you.
            manual: isManualAnnounced(announced),
          }),
        );
      })
      .catch((e) => {
        console.warn("next-open indicator: announce read failed", e);
        if (!cancelled) setAnnouncedNextOpen(null);
      });
    return () => {
      cancelled = true;
    };
  }, [workflowEnabled, visible, workspace.project_path]);

  /**
   * Fire a skill command into this workspace's live CC session, on an explicit click only.
   *
   * ⚠️ **Every skill button routes through here, and here routes through ONE funnel**
   * (`fireSkillCommand` → `injectCommand`). This replaced a hand-rolled `invoke("cc_input", …)`
   * that duplicated both the `.catch` and the `\r` payload rule — a second injection path for
   * the same rule, which is what task 2.6's "funnel every send through ONE function" forbids.
   *
   * Error surfacing: `console.warn` for diagnosis (inside `injectCommand`), NO error overlay —
   * replacing a working terminal with an error, over a command the user can simply type, would
   * be worse — and, since M17 WP3, the dismissible `injectFailure` toast
   * when `cc_inject` refuses (a remote pane that never got ready).
   */
  const fireSkill = (
    command: string,
    purpose: InjectPurpose = "workflow",
  ): Promise<string | null> => {
    const sessionId = workspace.cc_session_id;
    // Unreachable from a click (the row does not render without one); the companion link checks
    // the same `commands` first, so this only guards a race with a relaunch.
    if (sessionId === null)
      return Promise.resolve("This workspace has no running session.");
    return fireSkillCommand(sessionId, command, showError, purpose);
  };

  // The ungated `clear` button, built once and placed in ONE of two spots below: inside the
  // skill row before `restore`, or alone when the row is absent. Never both — the row's
  // presence decides, so the two placements cannot render together.
  const skillRowShown = showSkillButtons({
    workflowEnabled,
    ccSessionId: workspace.cc_session_id,
  });
  const clearShown = showClearButton({
    ccSessionId: workspace.cc_session_id,
  });
  // M19 WP4 — `core`: a stock command every agent has (operator kept it for agy, P1
  // verify-human), so `cc_inject`'s workflow gate must not refuse it. M21 WP4: the ONE clear
  // fire, shared by the button and the companion link's `run_command clear`.
  const fireClear = () => fireSkill(CLEAR_COMMAND, "core");
  const clearButton = clearShown ? (
    <button
      type="button"
      className="workspace-skill-btn workspace-clear-btn"
      data-testid={CLEAR_TESTID}
      aria-label={`Run ${CLEAR_COMMAND} in ${workspace.display_name}`}
      title={CLEAR_TITLE}
      onClick={() => void fireClear()}
    >
      {CLEAR_LABEL}
    </button>
  ) : null;

  // M13 WP3 — the live session id, mirrored into a ref so `awaitFreshSessionId` can watch
  // it CHANGE after a relaunch. The id arrives by a push (XtermPane's `onSessionId` → App state
  // → back down as this prop), which a promise cannot await; a ref updated every render is the
  // only place a polling closure can read the current value without going stale.
  // ⚠️ Written in an EFFECT, not during render. Assignment-on-render trips eslint's
  // `Cannot access refs during render` as an ERROR (it caught this), and the rule is pointing at
  // something real: a render-phase ref write can land for a render React later discards, so the
  // polling closure would read a value that was never committed. The same latest-ref-via-effect
  // idiom is used by `XtermPane`'s `onSessionIdRef` (which is likewise written inside a
  // `useEffect`).
  //
  // ⚠️ **This rule is about LATEST-VALUE refs, not all refs** (reconciled 2026-08-18, paydown
  // WP3). `XtermPane` deliberately assigns `handleRelaunchRef`/`fitAndResizeRef` DURING render,
  // and that is correct: those are imperative-handle forwarding refs, never read during render.
  // The full discriminator lives at `XtermPane.tsx`'s `handleRelaunchRef` assignment — read it
  // before concluding either file is wrong.
  const ccSessionIdRef = useRef(workspace.cc_session_id);
  useEffect(() => {
    ccSessionIdRef.current = workspace.cc_session_id;
  }, [workspace.cc_session_id]);

  // M13 WP3 — one Recycle at a time. Guards the double-click: the sequence takes tens of
  // seconds (figures: `RECYCLE_TIMEOUT_MS`, the single authority), so a second click mid-run
  // would start a competing operation against the same session and both would race the same
  // signals.
  const [recycling, setRecycling] = useState(false);

  // Paydown WP7 — abort an in-flight Recycle when this workspace unmounts.
  //
  // ⚠️ Closing a workspace REMOVES it from the WorkspaceList array, so this component genuinely
  // unmounts (the documented exception to "all workspaces stay mounted" — a center-stage switch
  // only flips `display`). A Recycle runs up to 3 minutes, so that gesture lands mid-operation
  // easily. Without this, step 4 cleared the unclean-exit flag and then `relaunch()` below
  // **silently no-opped on the nulled `ccPaneRef`** — leaving a session that never respawned with
  // its flag wrongly clear, so the next open announced nothing instead of offering `--continue`.
  //
  // ⚠️ A ref, not state: the controller must survive re-renders unchanged, and aborting is a
  // cleanup effect, never a render-time concern.
  const recycleAbortRef = useRef<AbortController | null>(null);
  useEffect(
    () => () => {
      recycleAbortRef.current?.abort();
    },
    [],
  );

  /**
   * Run the Recycle operation for this workspace, on an explicit click only.
   *
   * ⚠️ This is NOT a skill button and does NOT go through `fireSkill` (`recycleButton.ts` says
   * why); it is wired to `recycleSession`.
   *
   * ⚠️ The failure arm is surfaced, not swallowed. `recycleSession` never throws — every failure
   * is a value — so the only way a refused handoff becomes visible is if this caller reads it.
   */
  const fireRecycle = (): boolean => {
    const sessionId = workspace.cc_session_id;
    // ⚠️ **RETURNS WHETHER IT ACTUALLY STARTED** — the button ignores this, but the supervisor
    // must not. It announces the recycle BEFORE calling, and the `FireLedger` has already
    // claimed the turn, so a silent `return` here leaves the turn neither fired nor recycled
    // and never reconsidered — with a log line asserting the opposite. The two refusal arms
    // are NOT equivalent: `recycling` is genuinely protective (a second recycle on top of a
    // running one), while a null session id means there was nothing to recycle at all.
    if (sessionId === null || recycling) return false;
    setRecycling(true);
    const ac = new AbortController();
    recycleAbortRef.current = ac;
    void recycleSession({
      signal: ac.signal,
      workspaceId: workspace.id,
      projectPath: workspace.project_path,
      ccSessionId: sessionId,
      relaunch: () => ccPaneRef.current?.relaunch(),
      // Poll the mirrored ref for an id that is BOTH non-null AND different from the one we
      // just killed. ⚠️ Waiting for merely non-null would return the DEAD id immediately, since
      // the prop still holds it until the respawn resolves — and the restore would then be typed
      // into a killed PTY, failing silently.
      awaitFreshSessionId: () =>
        waitForFreshSessionId(ccSessionIdRef, sessionId),
      // M17 WP3 — a refused handoff / restore injection shows the "not sent" toast.
      onInjectFailure: (step, reason) =>
        showError(recycleInjectFailure(step, reason)),
      // ⚠️ No `onProgress`. It exists on the interface for a caller that renders progress, and
      // this one does not: the CC pane is right there and shows the handoff running. Wiring a
      // state setter that only ever feeds an unread variable would be surface with no reader.
    })
      .then((outcome) => {
        // ⚠️ `aborted` is deliberately NOT warned. The other reasons describe something that
        // happened TO the operator's session; `aborted` means they closed the workspace, so there
        // is nothing to tell them and no surface left to tell it on. Logging it would make an
        // ordinary close read as a defect in the log.
        if (!outcome.ok && outcome.reason !== "aborted") {
          // ⚠️ `console.warn`, matching the row's established failure channel: replacing a
          // working terminal with an error overlay, over an operation the user can retry, would
          // be worse. The reason distinguishes "nothing happened" from "recycled — now restore
          // by hand", which is exactly why Phase 2 split the two.
          console.warn(
            `recycle: ${workspace.display_name} did not complete (${outcome.reason})`,
          );
        }
      })
      .finally(() => {
        // Drop the controller once the run is over — a stale one would have `abort()` called on
        // it at unmount, which is harmless but makes the ref lie about whether a run is in flight.
        if (recycleAbortRef.current === ac) recycleAbortRef.current = null;
        setRecycling(false);
      });
    return true;
  };

  // ═══════════════════════════════════════════════════════════════════════════
  // M15 WP4 — THE SUPERVISOR'S FIRST PRODUCTION CALLER.
  //
  // ⚠️ **THE RECYCLE REUSES `fireRecycle` — THERE IS NO SECOND RECYCLE CALL SITE.**
  // `recycleSession`'s own header rule is "every caller enters here", and the standing local
  // defect shape is *a mechanism correct in itself behind a caller that does not honor it*. A
  // separate programmatic path would duplicate the `recycling` re-entrancy guard, the
  // AbortController wiring, and the failure-arm surfacing — three chances to diverge.
  //
  // ⚠️ `fireRecycle` no-ops when `recycling` is true or the session id is null — protective for
  // the first arm, but NOT a benign outcome for the second, so it now REPORTS which happened and
  // `onRecycle` below logs the declined case distinctly. (The old comment framed both arms as
  // purely protective; that reading is what let an announced-but-never-started recycle look fine.)

  // M14 WP0 Phase 2 — flip the supervisor toggle for this project.
  //
  // ⚠️ **OPTIMISTIC, WITH AN EXPLICIT REVERT — not fire-and-forget.** The write can genuinely
  // reject (the backend errors when no project record exists rather than silently inserting), and
  // a toggle that stayed flipped after a failed write would tell the operator supervision is off
  // while it is still firing. That is the worst possible direction for this particular control.
  // ⚠️ `console.warn` matches the established failure channel for this header (M13's decision —
  // an overlay over a working terminal is worse than a log line).
  const toggleSupervisor = useCallback(() => {
    // ⚠️ The flip + revert-target decision lives in `supervisorToggleAction` so a test can drive
    // it; `ccInputRouting.ts` carries the same rationale for the pane's input handler. The
    // load-bearing part is `revertTo`, which is `previous` and NOT `!next` — they differ when the
    // value had not loaded yet (see that module's header).
    const { next, revertTo: previous } = supervisorToggleAction(
      supervisorEnabledRef.current,
    );
    setSupervisorEnabled(next);
    void setProjectSupervisorEnabled(workspace.project_path, next).catch(
      (e) => {
        console.warn(
          `supervisor toggle: could not persist ${next ? "ON" : "OFF"} for ` +
            `${workspace.display_name} — reverting`,
          e,
        );
        setSupervisorEnabled(previous);
      },
    );
  }, [workspace.project_path, workspace.display_name]);

  // M14 WP0 — the unsent-input watermark for THIS workspace's CC pane.
  //
  // ⚠️ **A REF, FOR THE SAME REASON `FireLedger` IS ONE.** The turn-end callback is registered
  // once and closes over what it captured; a watermark recreated per render would read `false`
  // on every turn and suppress nothing — a feature that silently never fires, which is the
  // failure shape this milestone keeps hitting. ⚠️ Lives here rather than inside `XtermPane`
  // because `useSupervisor` is hosted here and must read it at fire time.
  useSupervisor({
    workspaceId: workspace.id,
    projectPath: workspace.project_path,
    // ⚠️ Read at FIRE time, not captured — the operator starts typing during the sweep's
    // ~3s adjudication window, which is precisely the reported defect.
    hasUnsentInput: () => unsentInputRef.current?.unsentInput === true,
    // ⚠️ The M10.9 gate. With it OFF the app must be byte-identical to one that never had the
    // workflow features, so supervision is off entirely rather than merely quiet.
    // M17 WP6 — AND the workspace kind: the supervisor is absent on a remote workspace. The gate
    // value itself is untouched; the kind is a second, independent condition.
    enabled: workflowEnabled && surfaces.supervisor,
    storedModeRef: storedDriveModeRef,
    // ⚠️ M14 WP0 — the third per-turn condition. A REF, not a value: see the host's doc.
    supervisorEnabledRef,
    ccSessionIdRef,
    onRecycle: (info) => {
      // ⚠️ **THE ANNOUNCEMENT IS GATED ON THE RECYCLE ACTUALLY STARTING.** It used to precede
      // the call, which read as a courtesy but was a false statement whenever `fireRecycle`
      // declined — and the `FireLedger` has ALREADY claimed this turn (`fanOut.ts`, before the
      // recycle decision), so a declined recycle is neither fired nor recycled and is never
      // reconsidered. Announcing first made that silent stall's only diagnostic assert the
      // opposite of what happened.
      //
      // The operation is unattended and takes up to 3 minutes, so the started case still must
      // say so: without it an operator returning to the pane sees a session that restarted for
      // no visible reason. `console.warn` matches the row's established failure channel (an
      // overlay over a working terminal would be worse — M13's decision).
      if (fireRecycle()) {
        console.warn(
          `supervisor: recycling ${workspace.display_name} at ${info.tokens} tokens — ` +
            `deferring /${info.skill} to the fresh session`,
        );
        return "started";
      }
      // ⚠️ The declined arm is logged DISTINCTLY, not merely skipped. This is the turn the
      // ledger consumed for nothing; naming it is the only way the stall is diagnosable, and
      // it is exactly the case the deferred behavioral checks would otherwise hit blind.
      console.warn(
        `supervisor: recycle DECLINED for ${workspace.display_name} at ${info.tokens} tokens ` +
          `(${workspace.cc_session_id === null ? "no CC session" : "a recycle is already running"}) — ` +
          `/${info.skill} was NOT fired and this turn will not be reconsidered`,
      );
      return "declined";
    },
  });

  // QoL-WP3 — auto-focus the LEFT CC terminal on the false→true `visible` edge (and on
  // mount when already visible), since the always-active XtermPane's own focus never
  // re-fires on a center-stage switch. rAF-deferred: focusing a parked element is
  // unreliable in WKWebview, so we wait for the off-viewport→on-viewport layout flip to
  // settle (the non-obvious bit — mirrors XtermPane's own rAF-then-focus). focus() only,
  // never a PTY byte, so a switch can't inject a spurious prompt line. (See commit + WIP
  // for the operator decision to always focus CC-left for v1.)
  // M6 WP10 — handle for the RIGHT-panel second terminal (TerminalPane → XtermPane),
  // threaded down through RightPanelHost. Lives here beside ccPaneRef + the zoom router
  // so both terminal handles are co-located with the keydown listener that targets them.
  const termPaneRef = useRef<XtermPaneHandle>(null);
  useEffect(() => {
    if (!visible) return;
    const raf = requestAnimationFrame(() => ccPaneRef.current?.focus());
    return () => cancelAnimationFrame(raf);
  }, [visible]);

  // M6 WP3 — the outer left/right split ratio. App-global-PERSISTED (one localStorage
  // key, mirroring the file-tree rail's model — UI chrome, not project data), but held
  // in per-Workspace useState: each mounted workspace keeps its OWN live copy. So
  // "app-global" means the shared key, not shared live state — cross-workspace sync is
  // by REMOUNT (a fresh workspace seeds from the key), not cross-instance live updates.
  // Fine for the single-window switch-on-display pattern. The derived
  // `grid-template-columns` overrides the App.css 1fr/1fr default via an inline style on
  // `.workspace`. The three ratio presets are cycled by the header button; the two
  // collapse toggles (◀ CC / ED ▶) hide a half (the state shape carries `collapsed`).
  const [splitState, setSplitState] = useState<SplitState>(loadSplitState);
  const cycleSplit = () =>
    setSplitState((s) => {
      const next: SplitState = { ...s, ratio: cycleRatio(s.ratio) };
      saveSplitState(next);
      return next;
    });
  // M6 WP3 — collapse a half (◀ CC / ED ▶). The collapsed half gets
  // display:none (below), which makes XtermPane's existing offsetParent===null
  // fit-guard skip fitting to 0 — no crash, PTY stays alive. Toggling the same
  // half restores to the last ratio (toggleCollapse preserves `ratio`).
  const toggleSplitCollapse = (half: "left" | "right") =>
    setSplitState((s) => {
      const next = toggleCollapse(s, half);
      saveSplitState(next);
      return next;
    });
  const leftCollapsed = splitState.collapsed === "left";
  const rightCollapsed = splitState.collapsed === "right";

  // M6 WP3 — nudge a terminal re-fit when the CC half un-collapses
  // (display:none → shown). The ResizeObserver on the xterm host usually catches the
  // box going 0 → real, but a display flip is not guaranteed to fire it under
  // WKWebView, so we explicitly refit on the leftCollapsed false-edge. rAF-deferred
  // so the layout settles first (same pattern as the visible-edge focus above);
  // fitAndResize's offsetParent guard makes it a no-op if still hidden. Left-only by
  // design — the right half needs no nudge: only xterm's FitAddon has the display-flip
  // race; RightPanelHost's own ResizeObserver handles the editor side.
  useEffect(() => {
    if (leftCollapsed) return;
    const raf = requestAnimationFrame(() => ccPaneRef.current?.refit());
    return () => cancelAnimationFrame(raf);
  }, [leftCollapsed]);

  // M6 WP4 — live CC-terminal font size (focus-scoped ⌘+/⌘−/⌘0 zoom). App-global,
  // mirroring the editor's fontZoom + the WP3 split state (UI chrome, persisted under
  // one localStorage key; a fresh workspace inherits the last zoom). Seeded from
  // localStorage so it agrees with XtermPane's constructor seed. Workspace doesn't
  // RENDER the size (xterm owns the visual via the setFontSize handle) — useState is
  // only the batch-safe store the functional updater reads the prior size from, so the
  // value binding is intentionally unused; only the setter is.
  const [, setTerminalFontSize] = useState<number>(loadTerminalFontSize);
  // Apply a zoom ACTION ("in"/"out"/"reset"). The next size is computed INSIDE the
  // functional setState updater so it always reads the latest committed size — even
  // when several chords fire within one React batch (the updater is the only
  // batch-safe source of the prior value; a captured `current` or a ref synced via a
  // post-commit effect would all see the same stale value mid-batch). The persist +
  // the xterm apply ride along in the updater (it returns the same value it sets, so
  // it stays a pure-enough updater — no extra render, and React calls it once per
  // queued update with the running value).
  // M6 WP10 — `target` chooses WHICH terminal the chord zooms ("cc" left half / "right"
  // panel terminal). The SIZE is shared: one localStorage key (claudesk.terminal.fontSize),
  // one useState store — so a zoom in either terminal moves the persisted size, and the
  // OTHER terminal re-seeds from it on its next mount/refit (the shared-key decision). We
  // apply the new size to ONLY the focused terminal here so the gesture zooms the one the
  // user is looking at; the other catches up when re-seeded (a persistently-mounted
  // background terminal lags until its next refit). Both share the batch-safe
  // functional updater so several chords in one React batch read the latest committed size.
  const applyTerminalZoom = (
    action: "in" | "out" | "reset",
    target: "cc" | "right",
  ) => {
    setTerminalFontSize((prev) => {
      const next =
        action === "reset"
          ? DEFAULT_TERMINAL_FONT_PX
          : nextTerminalFontSize(prev, action);
      saveTerminalFontSize(next);
      const pane = target === "cc" ? ccPaneRef.current : termPaneRef.current;
      pane?.setFontSize(next);
      return next;
    });
  };

  // M6 WP4 — FOCUS-SCOPED zoom routing. The editor's ⌘+/⌘−/⌘0 is a CM6 keymap that
  // fires only when CodeMirror holds DOM focus. xterm forwards keystrokes to the PTY,
  // so the same chord pressed while the terminal is focused would otherwise reach CC
  // (or trigger WKWebView page-zoom), not a zoom handler. This capture-phase listener
  // closes that gap: when the LEFT (CC terminal) half holds focus, it intercepts the
  // zoom chord, applies+persists the terminal zoom, and preventDefault+stopPropagation
  // so it never reaches the PTY or the browser. When the RIGHT (editor) half is focused
  // it does NOTHING — the existing CM6 keymap handles it unchanged. Gated on `visible`
  // (only the center-stage workspace routes). Registered on this workspace's root, not
  // the document, so backgrounds never react.
  useEffect(() => {
    const root = rootRef.current;
    if (!root || !visible) return;
    const onKeyDown = (e: KeyboardEvent) => {
      const action = terminalZoomForChord(e);
      if (!action) return;
      // Route by which surface holds focus. Read the LIVE DOM focus (not the React
      // `focusHalf` state) to avoid a stale-closure race (the state may lag a
      // just-changed focus by a render).
      const half = deriveFocusHalf(document.activeElement);
      if (half === "left") {
        // CC terminal (left half) — WP4 behavior, unchanged.
        e.preventDefault();
        e.stopPropagation();
        applyTerminalZoom(action, "cc");
        return;
      }
      // M6 WP10 — the RIGHT half is one of several panels; only the second TERMINAL
      // wants the chord (the editor/diff have their own ⌘+/⌘−/⌘0 — CM6's keymap). The
      // term-pane's elements are focusable only when that panel is front (the others
      // are display:none), so "focus inside term-pane" == "terminal panel is the focused
      // right surface". When it is, zoom the right-panel terminal and swallow the chord;
      // otherwise fall through so the editor's keymap handles it unchanged.
      if (
        half === "right" &&
        deriveRightSurface(document.activeElement) === "terminal"
      ) {
        e.preventDefault();
        e.stopPropagation();
        applyTerminalZoom(action, "right");
      }
    };
    root.addEventListener("keydown", onKeyDown, true); // capture phase
    return () => root.removeEventListener("keydown", onKeyDown, true);
    // Keyed only on `visible` (the gate). The handler captures no changing state — the
    // current size is read inside applyTerminalZoom's functional updater, and dispatch
    // goes through the stable ccPaneRef — so the listener lives for the visible-edge's
    // lifetime, the same shape as the focusin/focusout effect below.
  }, [visible]);

  useEffect(() => {
    const root = rootRef.current;
    if (!root || !visible) {
      setFocusHalf("none");
      return;
    }
    // focusin bubbles (unlike focus) so a single listener on the root sees focus landing
    // anywhere inside either half. focusout's relatedTarget is where focus is GOING —
    // deriving the half from it (not the leaving element) keeps the accent correct when
    // moving directly from one half to the other, and clears to "none" on focus leaving
    // the workspace entirely (relatedTarget null or outside both halves).
    const onFocusIn = (e: FocusEvent) => {
      setFocusHalf(deriveFocusHalf(e.target));
      // M21 WP3 — the companion focus record: where the phone's keys for this workspace land
      // (arch §F). Written by REAL focus here, never derived from `document.activeElement`.
      noteFocus(workspaceId, companionSurfaceFor(e.target));
    };
    const onFocusOut = (e: FocusEvent) =>
      setFocusHalf(deriveFocusHalf(e.relatedTarget));
    root.addEventListener("focusin", onFocusIn, true);
    root.addEventListener("focusout", onFocusOut, true);
    return () => {
      root.removeEventListener("focusin", onFocusIn, true);
      root.removeEventListener("focusout", onFocusOut, true);
    };
  }, [visible, workspaceId]);

  // The phone's `remote_session`: a local Claude Code workspace whose session is running.
  const remoteSessionShown =
    surfaces.remoteControl && workspace.cc_session_id !== null;

  // M21 WP3 — tell the companion link which commands exist here, from the SAME booleans that
  // render the clear / restore buttons above and gate the Docs tab (never a copy of their
  // conditions; `RightPanelHost` renders the tab from this same funnel and inputs).
  useEffect(() => {
    setWorkspaceCommands(
      workspaceId,
      companionCommands({
        clear: clearShown,
        restore: skillRowShown,
        docs: workflowEnabled,
        remoteSession: remoteSessionShown,
        startWork: skillRowShown,
      }),
    );
  }, [
    workspaceId,
    clearShown,
    skillRowShown,
    workflowEnabled,
    remoteSessionShown,
  ]);
  // ...and forget this workspace when it closes (workspaces otherwise stay mounted).
  useEffect(() => () => dropWorkspace(workspaceId), [workspaceId]);

  // M21 WP4 — the companion link's handles on this workspace (arch §F). Each calls what the
  // matching control calls: `runCommand` is the header buttons' own `fireSkill` path, allowed
  // only for a command the header shows right now (`commands`, written above from the SAME
  // booleans that render the buttons). Registered for as long as this workspace is mounted,
  // so an unregistered id IS a workspace that is not open. `fireSkill` is read through a ref so
  // the registration happens once per workspace, not on every render.
  const companionFireRef = useRef({ fireClear, fireSkill });
  const companionSessionRef = useRef(workspace.cc_session_id);
  useEffect(() => {
    companionFireRef.current = { fireClear, fireSkill };
    companionSessionRef.current = workspace.cc_session_id;
  });
  useEffect(
    () =>
      registerWorkspaceTargets(workspaceId, {
        focusTerminal: () => ccPaneRef.current?.focus(),
        relaunch: () => ccPaneRef.current?.relaunch(),
        mayTakeFocus: () => {
          const held = document.activeElement;
          if (held === null || held === document.body) return true;
          return (
            rootRef.current?.contains(held) === true &&
            held.closest('[role="dialog"], [role="alertdialog"]') === null
          );
        },
        runCommand: async (command) => {
          if (!commandsFor(workspaceId).includes(command))
            return {
              code: "surface_absent",
              message: COMMAND_ABSENT[command],
            };
          if (command === "remote_session")
            // `null` = accepted: Rust types `/rc` if it must and pushes the ID to the phone.
            return invoke<Refusal | null>("companion_remote_session", {
              workspaceId,
              sessionId: companionSessionRef.current,
              projectPath: workspace.project_path,
            }).catch((e) => ({
              code: "internal" as const,
              message: String(e),
            }));
          // The buttons' own fires: clear's, and the skill row's `fireSkill(command)`.
          const fire = companionFireRef.current;
          const toast =
            command === "clear"
              ? await fire.fireClear()
              : await fire.fireSkill(PHONE_SKILLS[command]);
          return toast === null ? null : { code: "internal", message: toast };
        },
        // `keys` with the record on the terminal: the VT bytes through THE injection funnel
        // (`sendTerminalKeys` → `injectCommand` → `cc_inject`; a remote pane is prepared by the
        // backend first). Never `cc_input`, never a synthetic event.
        terminalKeys: async (keys) => {
          const sessionId = companionSessionRef.current;
          if (sessionId === null)
            return {
              code: "surface_absent",
              message: "This workspace has no running session.",
            };
          const why = await sendTerminalKeys(sessionId, keys);
          return why === null ? null : { code: "internal", message: why };
        },
        scrollTerminal: async (lines) => {
          const r = ccPaneRef.current?.scroll(lines) ?? { kind: "absent" };
          switch (r.kind) {
            case "moved":
              return null;
            case "wheel": {
              const sessionId = companionSessionRef.current;
              if (sessionId === null)
                return {
                  code: "surface_absent",
                  message: "This workspace has no running session.",
                };
              const why = await sendTerminalBytes(
                sessionId,
                r.bytes,
                `${Math.abs(lines)} wheel tick(s)`,
              );
              return why === null ? null : { code: "internal", message: why };
            }
            case "still":
              return { code: "surface_absent", message: NOTHING_TO_SCROLL };
            case "refuse":
              return {
                code: "surface_absent",
                message:
                  "The program in this terminal does not take scrolling from outside.",
              };
            case "absent":
              return {
                code: "surface_absent",
                message: "This workspace's terminal is not ready yet.",
              };
          }
        },
      }),
    [workspaceId, workspace.project_path],
  );

  return (
    <div
      ref={rootRef}
      className="workspace"
      data-testid={`workspace-${workspace.id}`}
      data-visible={visible ? "true" : "false"}
      // QoL — a hidden workspace is pushed off-viewport (not `display:none`, which would
      // break FitAddon/serialize), so it stays in the tab order + a11y tree unless we
      // mark it `inert`. `inert` removes the off-screen editor + live PTY from keyboard
      // focus and screen-reader announcement without affecting layout or serialization.
      inert={!visible}
      // M4 WP4b — only the center-stage workspace lights a half; backgrounds stay "none".
      data-focus-half={visible ? focusHalf : "none"}
      // Always display:grid (real dimensions → FitAddon works); hidden workspaces
      // are pushed off-viewport instead of `display:none`. See the header comment:
      // this is what keeps background xterm buffers serializable for the WP3
      // filmstrip mirror while xterm pauses their off-screen renderer.
      style={
        // M6 WP3 — the split ratio drives grid-template-columns (overrides the
        // App.css 1fr/1fr default). Applied in BOTH branches so a backgrounded
        // workspace lays out at the same track as it will when promoted (keeps
        // FitAddon sizing the background terminal correctly).
        visible
          ? {
              display: "grid",
              gridTemplateColumns: gridColumnsFor(splitState),
            }
          : {
              display: "grid",
              gridTemplateColumns: gridColumnsFor(splitState),
              position: "absolute",
              left: "-99999px",
              top: 0,
              // Match the on-stage footprint so FitAddon sizes the background
              // terminal the same as it will appear once promoted.
              width: "100%",
              height: "100%",
            }
      }
    >
      <div className="workspace-header" data-testid="workspace-header">
        <span className="workspace-header-name">{workspace.display_name}</span>
        {/* M12 WP3 Phase 5 — the already-open indicator. Reads back what this workspace
            WOULD fire on its next open, so the unclean flag stops being write-only: WP2's ⏸
            set it with no way to confirm the click landed short of reading
            `session-state.json` by hand, which is why the operator deferred WP2's hard-kill
            verification. A PREDICTION, never an instruction — nothing consumes this string.
            Both this and the button below are GATED (the label states workflow state; the
            button sends a workflow skill), unlike Phase 3.5's ungated `--continue` announce. */}
        {nextOpen !== null && (
          <span
            className="workspace-header-nextopen"
            data-testid="workspace-header-nextopen"
            title={`On next open, this workspace ${nextOpen}`}
          >
            ↻ {nextOpen}
          </span>
        )}
        {surfaces.supervisor && (
          <SupervisorHeaderControl
            projectPath={workspace.project_path}
            displayName={workspace.display_name}
            workflowEnabled={workflowEnabled}
            visible={visible}
            enabled={supervisorEnabled ?? true}
            unsentInput={unsentInput}
            onToggle={toggleSupervisor}
          />
        )}
        {/* M13.5 WP4 P2 — the drive-mode readout. ⚠️ GATED: `workspaceDriveModeReadout` returns
            null when the gate is off, so with workflow features disabled this element does not
            exist in the DOM at all — not hidden, not disabled, not an empty reserved slot
            (`useWorkflowFeaturesEnabled`'s contract). The gate decision lives in the pure module;
            this render follows the data, the same shape the picker cell uses.
            ⚠️ THIS IS A DELIBERATE REVERSAL of M12's "picker row ONLY" placement, not an
            oversight — design prior `set-a-spawn-time-choice-where-the-spawn-is-chosen` names
            this exact edge as untested ("a setting read at creation that is ALSO
            live-reconfigurable later, which may want both"). ⚠️ The MODEL OVERRIDE does not come
            along: it is fixed at spawn for the process's life and stays picker-row-only. */}
        {driveModeReadout &&
          (editingDriveMode ? (
            /* M13.5 WP4 — the editor. ⚠️ A native <select> is CORRECT here, and the model
               override's "do NOT validate" rule must NOT be generalized to it: the four modes are
               a CLOSED set, and one bad string fails serde on read and takes the WHOLE project
               list down (not just this row). See `cc/driveMode.ts`'s blast-radius table.
               ⚠️ Options come from the shared `DriveModeOptions` — no second vocabulary. */
            <select
              ref={driveModeSelectRef}
              className="workspace-header-drivemode-select"
              data-testid="workspace-header-drivemode-select"
              value={storedDriveMode ?? ""}
              aria-label={`Workflow drive mode for ${workspace.display_name}`}
              title={driveModeReadout.title}
              onChange={(e) =>
                chooseDriveMode(
                  e.target.value === "" ? null : (e.target.value as DriveMode),
                )
              }
              onBlur={() => setEditingDriveMode(false)}
              onKeyDown={(e) => {
                // Keep Escape/typing away from the workspace's own key handlers.
                e.stopPropagation();
                if (e.key === "Escape") {
                  e.preventDefault();
                  setEditingDriveMode(false);
                }
              }}
            >
              <DriveModeOptions />
            </select>
          ) : (
            /* ⚠️ ITS OWN HIT REGION. The header now carries several adjacent clickable
               affordances (skill row, recycle, turn-nav, split control), which is the same
               structural risk M12 hit in the picker cell: a click meant for one control routed
               into another "presents as 'the control does nothing' and no unit test can see it."
               Every defence is copied from `CellValueLine`, which solved it: stopPropagation on
               BOTH pointerdown and click, plus an explicit Enter/Space mirror (a
               <span role="button"> has no implicit keyboard activation) and tabIndex. */
            /* ⚠️ R1 (paydown 2026-09-23, Option A) — DISABLED while an apply is queued. A second
               Apply during the wait is dropped at `resolveDriveMode`'s `respawnWanted` early
               return, so an editor that opened here would accept a pick that never applies. */
            <span
              role="button"
              tabIndex={0}
              className={`workspace-header-drivemode${driveModeReadout.isStale ? " is-stale" : ""}${respawnWanted ? " is-queued" : ""}`}
              data-testid="workspace-header-drivemode"
              aria-disabled={respawnWanted || undefined}
              aria-label={
                respawnWanted
                  ? `Workflow drive mode for ${workspace.display_name}: ${driveModeReadout.text}, ${APPLY_PENDING_LABEL}.`
                  : `Workflow drive mode for ${workspace.display_name}: ${driveModeReadout.text}. Click to change.`
              }
              title={
                respawnWanted
                  ? queuedDriveModeTitle(driveModeReadout.text)
                  : driveModeReadout.title
              }
              onPointerDown={(e) => e.stopPropagation()}
              onClick={(e) => {
                e.stopPropagation();
                if (!respawnWanted) setEditingDriveMode(true);
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  e.stopPropagation();
                  if (!respawnWanted) setEditingDriveMode(true);
                }
              }}
            >
              ⇅ {driveModeReadout.text}
              {/* The stale marker. ⚠️ Purple, NOT the alarm-blue used for AwaitingInput — an
                  ambient signal that borrows the alarm's urgency erodes the alarm itself
                  (`[[semantic-distance-not-just-visual-distance-for-status-colour]]`). */}
              {driveModeReadout.isStale && (
                <span
                  className="workspace-header-drivemode-stale"
                  data-testid="workspace-header-drivemode-stale"
                >
                  {" "}
                  ⚠
                </span>
              )}
              {/* ⚠️ The QUEUED state must be visible. An apply that is waiting on a busy
                  agent otherwise looks like a click that did nothing, which is the write-only
                  problem this whole surface exists to fix. */}
              {respawnWanted && (
                <span
                  className="workspace-header-drivemode-pending"
                  data-testid="workspace-header-drivemode-pending"
                  title={APPLY_PENDING_LABEL}
                >
                  {" "}
                  ⏳
                </span>
              )}
            </span>
          ))}
        {toastState.toasts.length > 0 && (
          <div
            className="workspace-inject-toasts"
            data-testid="workspace-inject-toasts"
          >
            {toastState.toasts.map((t) => (
              <ToastRow
                key={t.id}
                toast={t}
                onDismiss={() => dispatchToast({ type: "dismiss", id: t.id })}
              />
            ))}
          </div>
        )}
        {/* M13.5 WP4 — the confirm. Rendered inside the header so it is scoped to THIS
            workspace (backgrounded workspaces stay mounted, so an app-level dialog would need a
            workspace id to disambiguate). ⚠️ Gated on `pendingDriveMode` alone: it can only be
            non-null via `chooseDriveMode`, which is itself only reachable from the gated
            selector — so no separate gate check is needed or wanted here. */}
        {pendingDriveMode && (
          <DriveModeConfirm
            next={pendingDriveMode.next ?? "None"}
            canApplyNow={readyToRespawn(
              statusState,
              workspace.cc_session_id !== null,
            )}
            onApply={() => resolveDriveMode("apply")}
            onCancel={() => resolveDriveMode("cancel")}
          />
        )}
        {/* M13 WP2 — the skill-button row: five fixed workflow commands as clicks. ⚠️ Recycle
            Session is NOT here — it is WP3's operation, and WP2 deliberately ships without it
            (an earlier version of this comment said "plus the Recycle button", which was false
            at the render site itself). ⚠️ GATED as a whole: every command is a companion-workflow
            skill, so with the gate off the row is ABSENT, not hidden or disabled. The ungated `clear`
            button is PLACED in it (before `restore`) but is not a member; see `clearButton.ts`. */}
        {/* The ungated `clear` button, alone, when the gated row below is absent. */}
        {!skillRowShown && clearButton}
        {/* M18 WP4 (D8) — in the skill-row slot, where the absent row would be: why it is absent. */}
        {hostNote !== null && (
          <div
            className="workspace-absent-host-note"
            data-testid={ABSENT_HOST_NOTE_TESTID}
            role="note"
          >
            <span
              className="workspace-absent-host-note-text"
              title={hostNote.tooltip}
            >
              {hostNote.text}
            </span>
            <button
              type="button"
              className="workspace-skill-btn"
              data-testid={`${ABSENT_HOST_NOTE_TESTID}-settings`}
              onClick={() => onOpenSettings(REMOTE_HOSTS_GROUP_ID)}
            >
              Settings
            </button>
          </div>
        )}
        {skillRowShown && (
          <div
            className="workspace-skill-row"
            data-testid="workspace-skill-row"
          >
            {SKILL_BUTTONS.map((btn) => (
              <Fragment key={btn.command}>
                {/* `clear` goes immediately before `restore` (`/clear` → `/session-restore`). */}
                {btn.command === RESTORE_COMMAND && clearButton}
                <button
                  type="button"
                  className="workspace-skill-btn"
                  data-testid={`workspace-skill-${btn.command.slice(1)}`}
                  aria-label={`Run ${btn.command} in ${workspace.display_name}`}
                  title={btn.title}
                  onClick={() => void fireSkill(btn.command)}
                >
                  {btn.label}
                </button>
              </Fragment>
            ))}
            {/* The sixth affordance: a SIBLING of the mapped skill buttons, not a member.
                Same row, same look, different wiring (`recycleButton.ts`). */}
            {showRecycleButton({
              workflowEnabled,
              ccSessionId: workspace.cc_session_id,
            }) && (
              <button
                type="button"
                className="workspace-skill-btn workspace-recycle-btn"
                data-testid={RECYCLE_TESTID}
                aria-label={`Recycle the CC session in ${workspace.display_name}`}
                title={recycleTitle(recycling)}
                disabled={recycling}
                onClick={fireRecycle}
              >
                {RECYCLE_LABEL}
              </button>
            )}
          </div>
        )}
        {/* M6 WP3 — the split-ratio control. Two collapse toggles (◀ CC / ED ▶)
            flank a cycle button whose label is the current ratio (3:1 / 2:2 / 1:3).
            Collapse + cycle are orthogonal: the cycle steps the three ratios; the
            toggles fully hide a half (and restore to the last ratio on re-click).
            At most one half collapsed at a time (toggleCollapse mutual exclusion). */}
        <div
          className="workspace-split-control"
          data-testid="workspace-split-control"
        >
          {/* M13.5 WP3 — step to the previous / next CC turn start.
              ⚠️ DELIBERATELY *NOT* IN THE SKILL-BUTTON ROW ABOVE. That row is gated as a whole
              (`showSkillButtons({workflowEnabled, …})`), and a "turn" is a plain Claude Code
              concept that exists for every user with or without `~/.claude/skills/` — nothing
              here reads `workflow-system/`, a skill, or a drive mode. Per the gate's
              applicability rule (`arch.md`: the gate applies PER ARM, by applicability, never by
              audience size) this surface is UNGATED and takes NO guard arm (AC-10). Putting it in
              the skill row would make it vanish whenever the gate is off. ⚠️ It lives INSIDE the
              split control (the shipped single button sat beside it) so the cluster reads as one
              ungated terminal-chrome group.
              ⚠️ PAIRED AFFORDANCES, per design-prior [[paired-actions-need-paired-affordances]]:
              prev and next are INVERSES, so both get a control of the same kind. A single
              backward-only button that dead-ends cannot support the actual task, which is
              SCANNING — stepping back and forward to re-locate a spot. */}
          {/* M17 WP6 — absent on a remote workspace, PERMANENTLY (operator ruling 2026-11-17): the
              jump reads xterm's buffer, which stays empty under tmux (arch §I). */}
          {surfaces.turnJump && (
            <>
              <button
                type="button"
                className="workspace-turn-nav-btn"
                data-testid="workspace-turn-prev"
                disabled={!turnNav.canPrev}
                aria-label={`Go to the previous turn start in ${workspace.display_name}`}
                title={
                  turnNav.fullscreen
                    ? TURN_NAV_FULLSCREEN_TITLE
                    : "Previous turn start"
                }
                onClick={() => {
                  // The pane owns the position; this re-reads the nav state from the pane right
                  // after the step rather than re-deriving it here (the two could then disagree —
                  // AC-5).
                  ccPaneRef.current?.stepTurn("prev");
                  const next = ccPaneRef.current?.turnNavState();
                  if (next) setTurnNav(next);
                }}
              >
                ↑
              </button>
              {/* AC-5 — the position readout. EMPTY at zero turns: two disabled arrows are
                  self-explanatory, and "0/0" is noise. ⚠️ The node is mounted UNCONDITIONALLY and only
                  its text is gated: a live region that mounts together with its first value is never
                  announced, so a conditional mount left the first turn silent (paydown WP8, I6). */}
              <span
                className="workspace-turn-nav-readout"
                data-testid="workspace-turn-readout"
                aria-live="polite"
                title={
                  turnNav.total > 0
                    ? `Turn ${turnNav.ordinal} of ${turnNav.total}` +
                      (turnSupervisorMark
                        ? ` — ${turnSupervisorMark.title}`
                        : "")
                    : undefined
                }
              >
                {/* Turn attribution — the `⚙` comes from the GATED supervisor readout, never from
                    `turnNav.origin` directly: this readout is ungated terminal chrome, so reading the
                    origin here would show the mark with workflow features OFF. */}
                {turnNav.total > 0 && turnSupervisorMark && (
                  <span
                    className="workspace-turn-origin"
                    data-testid="workspace-turn-origin"
                  >
                    {turnSupervisorMark.text}{" "}
                  </span>
                )}
                {turnNav.total > 0 ? `${turnNav.ordinal}/${turnNav.total}` : ""}
              </span>
              <button
                type="button"
                className="workspace-turn-nav-btn"
                data-testid="workspace-turn-next"
                disabled={!turnNav.canNext}
                aria-label={`Go to the next turn start in ${workspace.display_name}`}
                title={
                  turnNav.fullscreen
                    ? TURN_NAV_FULLSCREEN_TITLE
                    : "Next turn start"
                }
                onClick={() => {
                  ccPaneRef.current?.stepTurn("next");
                  const next = ccPaneRef.current?.turnNavState();
                  if (next) setTurnNav(next);
                }}
              >
                ↓
              </button>
            </>
          )}
          <button
            type="button"
            className={`split-collapse-btn${leftCollapsed ? " is-active" : ""}`}
            data-testid="split-collapse-cc"
            aria-label={
              leftCollapsed ? "Show CC terminal" : "Collapse CC terminal"
            }
            aria-pressed={leftCollapsed}
            title={
              leftCollapsed
                ? "Show CC terminal"
                : "Collapse CC (show editor only)"
            }
            onClick={() => toggleSplitCollapse("left")}
          >
            ◀ CC
          </button>
          <button
            type="button"
            className="split-cycle-btn"
            data-testid="split-cycle-btn"
            aria-label={`Split ratio ${splitState.ratio} — click to cycle`}
            title="Cycle split ratio (CC ↔ editor)"
            disabled={splitState.collapsed !== "none"}
            onClick={cycleSplit}
          >
            {splitState.ratio}
          </button>
          <button
            type="button"
            className={`split-collapse-btn${rightCollapsed ? " is-active" : ""}`}
            data-testid="split-collapse-ed"
            aria-label={
              rightCollapsed ? "Show editor panel" : "Collapse editor panel"
            }
            aria-pressed={rightCollapsed}
            title={
              rightCollapsed
                ? "Show editor panel"
                : "Collapse editor (show CC only)"
            }
            onClick={() => toggleSplitCollapse("right")}
          >
            ED ▶
          </button>
        </div>
        <WorkspaceStatusIndicator
          state={statusDisplayState ?? statusState}
          snippet={statusSnippet}
          link={statusLink}
        />
      </div>
      {/* M6 WP3 — the ◀ CC collapse hides the left half via display:none. That makes
          XtermPane's fitAndResize see host.offsetParent === null and SKIP fit()
          (no fit-to-0 crash); the PTY session stays alive. On restore, the
          ResizeObserver re-fires and fits to the recovered width. */}
      <div
        className="workspace-left"
        style={leftCollapsed ? { display: "none" } : undefined}
      >
        {/* M17 WP4 (AC-7) — while a remote pane reconnects, keys typed into it are DROPPED (never
            buffered: replaying them later could submit a stale reply into a CC that has moved
            on), so say so for as long as it lasts. Claudesk's own DOM, never the PTY stream; it
            sits above the terminal and goes away on re-attach. The one dim line per drop that the
            backend writes into the pane is unchanged. */}
        {statusLink?.status === "reconnecting" && (
          <div
            className="workspace-reconnect-strip"
            role="status"
            data-testid="workspace-reconnect-strip"
          >
            {reconnectStripText(statusLink.host)}
          </div>
        )}
        <XtermPane
          ref={ccPaneRef}
          workspaceId={workspace.id}
          projectPath={workspace.project_path}
          onSessionId={(sid) => {
            onSessionId?.(workspace.id, sid);
            // M17 WP4 (AC-1.2) — a remote host whose hook could not be registered says so here,
            // in the workspace's notices (its status dot would otherwise stay grey with no
            // explanation). M17 WP5 (AC-2.3) — so does an open whose check found
            // something the picker's label did not predict. A local project never asks.
            // paydown-2026-11-27 WP8 — each notice keeps its own kind (the open notice is info,
            // the hook warning an error), and a respawn's re-read neither duplicates the warning
            // nor brings back one the operator dismissed (`workspaceToasts.ts`).
            void readRemoteOpenToast(workspace.project_path).then((notices) => {
              for (const n of notices) dispatchToast({ type: "push", ...n });
            });
          }}
          // M17 WP5 (operator ruling) — an untrusted REMOTE folder (or, since M18 WP2, the
          // bypass-permissions warning) held back the auto-fired command: say so (a silent
          // non-fire reads as "nothing to resume"). Nothing failed, so it is an INFO notice
          // (paydown-2026-11-27 WP8).
          onAutoResumeWithheld={showInfoNotice}
          // paydown-2026-11-27 WP8 — a refused or failed OSC 52 copy (`osc52.ts`).
          onCopyFailed={showError}
          // M14 WP0 — feed the unsent-input watermark. ⚠️ ONLY the CC pane opts in: the
          // right-panel `TerminalPane` mounts this same component for a login SHELL, which the
          // supervisor never fires into, so a watermark fed from it would suppress CC's chain
          // because the operator typed in a different terminal. Same exclusion reasoning as
          // `markTurnStarts` and `pendingAction` below.
          onInputForwarded={(chunk) => {
            // The chunk arrives with terminal reports already stripped (`routeCcInput`). Empty
            // means it was reports only, which is not operator input: it must neither move the
            // watermark nor cancel a pending turn-attribution origin.
            if (chunk.length === 0) return;
            unsentInputRef.current?.push(chunk);
            // Turn attribution — operator input between a fire and its turn start means the turn
            // is not (only) the supervisor's, so the pending origin is dropped.
            cancelOrigin(workspace.id);
          }}
          // M13.5 WP3 — only the CC pane records turn-start markers. Same exclusion
          // reasoning as `pendingAction` below: `TerminalPane` mounts this component for a
          // login SHELL, which has no turns, so it never opts in (the prop defaults false).
          markTurnStarts
          // ⚠️ AC-6 — a new turn PUSHES fresh nav state, so the controls learn that an empty
          // list became non-empty. Without this edge the affordance could only ever learn the
          // truth from a click, which is the shipped defect: one dead click on a fresh session
          // left it dimmed and asserting "no earlier turn start" forever — a UI that lies.
          // The pane resets its position to the newest at the same moment.
          onTurnNavChange={(nav) => setTurnNav(nav)}
          // Turn attribution — the supervisor arms an origin just before it injects; the pane
          // claims it on the next turn start (`turnOrigin.ts`).
          claimTurnOrigin={() => claimOrigin(workspace.id, Date.now())}
          // M12 WP3 Phase 4 — the auto-resume action, read off the workspace model this
          // component already receives. NO new `Workspace` prop was needed: `pending_action`
          // rides on the record (set on the mint branch of `openReducer`, deliberately
          // dropped on the focus branch), so threading it is one line rather than a prop
          // chain through App → Workspace → XtermPane.
          //
          // ⚠️ Only the RIGHT-panel terminal is excluded: `TerminalPane` spawns a login
          // SHELL, not CC, so injecting a CC slash command there would type it at a bash
          // prompt. That pane simply never receives this prop (it defaults to `null`).
          pendingAction={workspace.pending_action}
          // The door that opened this workspace, for the backend's argv-arm gate. Rides
          // the same workspace record as `pending_action` for the same reason, but stays a
          // DISTINCT field: `pending_action === null` cannot distinguish the no-fire door from
          // "no signal", and the argv arm needs that distinction.
          openIntent={workspace.open_intent}
          // ⚠️ M13.5 WP4 — a drive-mode apply's respawn spawns ONCE as `turn-respawn`
          // through this ref; every other relaunch (`cc-relaunch`, Recycle) keeps the door above.
          // Why the difference is load-bearing: `cc/spawnArgs.ts`.
          spawnIntentRef={spawnIntentRef}
        />
      </div>
      <RightPanelHost
        workspaceId={workspace.id}
        projectPath={workspace.project_path}
        visible={visible}
        /* F-a WP4 — the LIVE session id for the Prompt panel's send path. Read straight off
           `workspace` on every render (the same source the skill-button row uses) rather than
           from `ccSessionIdRef`: a ref would not re-render the panel, so its send buttons would
           stay disabled after a session first appears. A recycle updates `workspace`, so this
           value tracks it. */
        ccSessionId={workspace.cc_session_id}
        onInjectFailure={showError}
        onSurfaceUnavailable={showInfoNotice}
        onDocsNotice={showDocsNotice}
        onCopyFailed={showError}
        workspaceProfile={workspaceProfile}
        workspaceAgent={workspaceAgent}
        collapsed={rightCollapsed}
        registerDirtyProbe={registerDirtyProbe}
        terminalPaneRef={termPaneRef}
      />
    </div>
  );
}

/**
 * One workspace notice row (`workspaceToasts.ts`). An `error` is red and an `alert`; an `info` is
 * neutral and a `status`. A row that asks to clear itself (`autoDismissMs`) does: the timer belongs
 * to the row's mount, so a docs notice that replaces it (a new id, a new key) starts its own.
 */
function ToastRow({
  toast,
  onDismiss,
}: {
  toast: Toast;
  onDismiss: () => void;
}) {
  const dismissRef = useRef(onDismiss);
  useEffect(() => {
    dismissRef.current = onDismiss;
  }, [onDismiss]);
  const ms = toast.autoDismissMs;
  useEffect(() => {
    if (ms === undefined) return;
    const t = setTimeout(() => dismissRef.current(), ms);
    return () => clearTimeout(t);
  }, [ms]);
  return (
    <div
      className={`workspace-inject-toast${toast.kind === "info" ? " is-info" : ""}`}
      role={toast.kind === "info" ? "status" : "alert"}
      data-testid="workspace-inject-toast"
      data-kind={toast.kind}
    >
      <span>{toast.text}</span>
      <button
        type="button"
        className="workspace-inject-toast-dismiss"
        aria-label="Dismiss"
        title="Dismiss"
        onClick={onDismiss}
      >
        ×
      </button>
    </div>
  );
}
