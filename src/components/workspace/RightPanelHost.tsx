// WP5 — RightPanelHost: per-workspace owner of the right half.
//
// Owns the active-panel state and swaps between the Editor (WP2/3), the git Diff
// viewer (WP4), and — once WP9 lands — a second terminal. Replaces the WP4 stopgap
// (an inline `useState` + segmented toggle that lived in Workspace.tsx).
//
// Panel selection is DIRECT-SELECT (not cycling): each panel has a ⌘⇧+mnemonic
// chord (⌘⇧E Editor / ⌘⇧D Diff / ⌘⇧T Terminal — P3) AND a clickable tab; both route
// through `selectPanel`. The chords fire via a capture-phase document listener (the
// WP1-proven pattern) so they work even while focus is inside a CodeMirror editor.
//
// CRITICAL invariant (CLAUDE.md "All workspaces stay mounted"): both panels stay
// MOUNTED and are hidden with `display:none` when not front, so each keeps its state
// (the editor's open file + scroll, the diff's selected file) across a panel switch
// AND across a center-stage switch. `visible` gates the active panel's liveness.

import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type Ref,
} from "react";
import { flushSync } from "react-dom";
import { EditorSplit, type EditorSplitHandle } from "./editor/EditorSplit";
import type { XtermPaneHandle } from "./XtermPane";
import { tabSwitchIndex } from "./editor/tabSwitchChord";
import { isCloseTabChord } from "./editor/closeTabChord";
import { newTerminalChord } from "./newTerminalChord";
import { sendModeForChord } from "./prompt/promptSendRouting";
import type { SendMode } from "./prompt/sendStagedDraft";
import { shouldCloseTerminalOnChord } from "./closeTerminalChord";
import { deriveRightSurface } from "./rightSurface";
import { loadDraft } from "./draftStore";
// M9 WP6a Phase 4 — DiffPanel + ProjectSearch (below) are the other two CodeMirror-bearing
// surfaces; lazy-loading them alongside the editor (PaneTabs) lets Rollup hoist all
// @codemirror/@uiw code into ONE shared async chunk that leaves `main`. Neither has a
// synchronous ref contract from here, so lazy is safe (SURFACE-2026-06-19-CM6-BUNDLE-SIZE-
// LAZY-LOAD). DiffPanel stays mounted (display:none-toggled) once resolved; ProjectSearch
// is already conditionally rendered with lifted state.
const DiffPanel = lazy(() =>
  import("./diff/DiffPanel").then((m) => ({ default: m.DiffPanel })),
);
import { TerminalPane } from "./TerminalPane";
import {
  canOpenTerminal,
  closeTerminal,
  initialTerminalList,
  isLastTerminal,
  openTerminal,
  switchTerminal,
  MAX_TERMINALS,
} from "./terminalList";
import {
  registerPanelTargets,
  type Refusal,
} from "../../companion/companionTargets";
import { setRightTab } from "../../companion/companionStore";
import { NOTHING_TO_SCROLL, scrollSlot } from "../../companion/panelScroll";
import type { PromptCompanionHandle } from "./prompt/PromptPanel";
import {
  availablePanels,
  panelForChord,
  defaultPanel,
  reconcilePanel,
  selectPanel,
  type RightPanel,
} from "./panelHost";
import { useWorkflowFeaturesEnabled } from "../../state/useWorkflowFeaturesEnabled";
import {
  isWorkflowApplicable,
  type ProfileReference,
} from "../../state/workflowApplicable";
import type { Agent } from "../../state/agentCaps";
import { useHostSubstrate } from "../../state/useHostSubstrate";
import { usePipMode, setPipModeOptimistic } from "../../state/usePipMode";
// M11 WP3 — LAZY, for the same reason as DiffPanel/ProjectSearch above
// (SURFACE-2026-06-19-CM6-BUNDLE-SIZE-LAZY-LOAD). WP2 imported this statically when the
// panel was just a file list; WP3 gave it a markdown renderer (react-markdown + remark-gfm
// + rehype-sanitize, ~157 KB minified / ~48 KB gzipped per WP1's measurement), which has no
// business sitting in the eagerly-loaded `main` chunk. It matters more here than for its
// siblings: the whole panel is behind a DEFAULT-OFF gate, so for a user who never enables
// workflow features this is a renderer downloaded on every launch and never rendered.
// No synchronous ref contract from here, so lazy is safe.
const DocsPanel = lazy(() =>
  import("./docs/DocsPanel").then((m) => ({ default: m.DocsPanel })),
);
// F-a WP3 — lazy for the same reason as its CodeMirror-bearing siblings above: it lets
// Rollup hoist all @codemirror/@uiw code into ONE shared async chunk that leaves `main`
// (SURFACE-2026-06-19-CM6-BUNDLE-SIZE-LAZY-LOAD). It has no synchronous ref contract from
// here, so lazy is safe.
const PromptPanel = lazy(() =>
  import("./prompt/PromptPanel").then((m) => ({ default: m.PromptPanel })),
);
import { FileFinder } from "./finder/FileFinder";
import { isFinderChord } from "./finder/finderChord";
import { FileTree, type FileTreeHandle } from "./filetree/FileTree";
import { isNewFileChord } from "./filetree/newFileChord";
import {
  proposeNewFilePath,
  proposeNewDirPath,
  collides,
} from "./filetree/newFilePath";
import {
  clampRailWidth,
  loadRailWidth,
  saveRailWidth,
  effectiveRailWidth,
} from "./filetree/railWidth";
const ProjectSearch = lazy(() =>
  import("./search/ProjectSearch").then((m) => ({ default: m.ProjectSearch })),
);
import { isSearchChord } from "./search/searchChord";
import {
  matchTargetFor,
  toWireQuery,
  totalMatchCount,
  type SearchQuery,
} from "./search/searchModel";
import type { FileMatches, HighlightTarget } from "./search/searchModel";
import {
  formatFindResults,
  type FlatMatch,
  type FindResultsBuffer,
  type ReplaceTarget,
} from "./search/findResultsBuffer";
import { replaceLineActions, scopeFor } from "./search/replaceActions";
import { replaceAllSpec, type ReplaceAllChoice } from "./search/replaceConfirm";
import { ConfirmModal } from "./editor/ConfirmModal";
import {
  deleteFileSpec,
  deleteFolderSpec,
  type DeleteFileChoice,
} from "./editor/confirmDialog";
import { labelForPath } from "./editor/PaneTabs";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  FS_CHANGE_EVENT,
  appliesToWorkspace,
  type FsChange,
} from "../../state/fsChange";
import { openSublime, openSublimeMerge } from "../../sublime/sublimeLaunch";
import { openFinder } from "../../finder/finderLaunch";
import { SublimeTextIcon } from "../../sublime/icons/SublimeTextIcon";
import { SublimeMergeIcon } from "../../sublime/icons/SublimeMergeIcon";
import { FinderIcon } from "../../finder/icons/FinderIcon";
import { OpenExternalIcon } from "./editor/OpenExternalIcon";
import { defaultAppTargetFor, openInDefaultApp } from "./editor/mediaIpc";
import { PipIcon } from "../../pip/icons/PipIcon";
import type { DocsNotice } from "./docs/remoteDocsCatchUp";
import {
  absentSurfaceNotice,
  workspaceSurfaces,
  type AnnouncedSurface,
} from "../../state/workspaceSurfaces";

interface RightPanelHostProps {
  /** The workspace id — keys the WP9 second-terminal session (one shell per workspace). */
  workspaceId: string;
  /** The workspace's project directory — passed to every panel + the Sublime launch buttons. */
  projectPath: string;
  /** True when this workspace is the focused/visible tab (display:block vs none). */
  visible: boolean;
  /**
   * M6 WP3 Phase 2 — true when the right half is collapsed by the ED▶ split toggle.
   * Applies display:none to `.workspace-right` (the panel + its state stay mounted —
   * collapse is a layout hide, not a teardown). Optional; defaults to not-collapsed.
   */
  collapsed?: boolean;
  /**
   * QoL-WP1 — register a probe that returns this workspace's current unsaved-doc count,
   * so App's workspace-close dirty guard can ask "does closing this discard edits?".
   * Registered on mount, unregistered (probe=null) on unmount. Optional so existing
   * callers/tests that don't wire it still work.
   */
  registerDirtyProbe?: (
    workspaceId: string,
    probe: (() => number) | null,
  ) => void;
  /**
   * M6 WP10 — forwarded to the second-terminal `TerminalPane` so the parent `Workspace`
   * (which owns the focus-scoped zoom router) can drive the shell xterm's `setFontSize`.
   * Mirrors how `Workspace` drives the CC pane via `ccPaneRef`; lives in `Workspace` so
   * both terminal handles sit beside the keydown router. Optional (tests/old callers omit).
   */
  terminalPaneRef?: Ref<XtermPaneHandle>;
  /**
   * F-a WP4 — the workspace's CC session id, forwarded to the Prompt panel's send path.
   *
   * ⚠️ **NOT AVAILABLE IN THIS COMPONENT BEFORE WP4 — it had to be threaded down.** The only
   * other `sessionId` here is a TERMINAL TAB's (`sessionId={t.id}`), which addresses a login
   * shell, not the CC session. Injecting a prompt into that would type the operator's text into
   * a bash prompt. Optional so existing callers/tests that don't wire it still work.
   *
   * ⚠️ Passed straight through on every render rather than captured — a recycle replaces the id.
   */
  ccSessionId?: string | null;
  /**
   * M17 WP3 P4.verify-human.2 — the workspace's "not sent" toast, handed to the Prompt panel. A
   * refused injection (a remote pane that never got ready) would otherwise reach only
   * `console.warn`. Optional so existing callers/tests that don't wire it still work.
   */
  onInjectFailure?: (toast: string) => void;
  /**
   * M17 WP6 (AC-4) — a chord (or a menu item that arrives as one) for a surface this workspace
   * does not have: the workspace shows this plain-words notice in its toast.
   */
  onSurfaceUnavailable?: (notice: string) => void;
  /**
   * M17 WP7 P3.verify-human.2 — the remote Docs panel's catch-up toast (or `null` to clear it),
   * shown in the workspace toast.
   */
  onDocsNotice?: (notice: DocsNotice) => void;
  /**
   * paydown-2026-11-27 WP8 — the second terminal's refused or failed OSC 52 copy, shown in the
   * workspace's notices as an error.
   */
  onCopyFailed?: (notice: string) => void;
  /**
   * F-b ruling 4 — the profile this workspace runs under (`useWorkspaceProfile`). A non-default
   * profile has no gated docs panel; `undefined` (not yet known) fails closed.
   * ⚠️ REQUIRED, deliberately: an optional prop would let a caller omit it and silently pick one
   * of the two defaults, and neither is safe to assume.
   */
  workspaceProfile: ProfileReference;
  /**
   * M19 WP4 — the agent CLI this workspace runs (`Workspace.agent`, from the row at open time),
   * the second input of `workspaceSurfaces` and the fourth of `isWorkflowApplicable`. `undefined`
   * (only a harness with no row) fails closed in both. ⚠️ REQUIRED for the same reason as
   * `workspaceProfile`.
   */
  workspaceAgent: Agent | undefined;
}

export function RightPanelHost({
  workspaceId,
  projectPath,
  visible,
  ccSessionId,
  onInjectFailure,
  onSurfaceUnavailable,
  onDocsNotice,
  onCopyFailed,
  collapsed = false,
  registerDirtyProbe,
  terminalPaneRef,
  workspaceProfile,
  workspaceAgent,
}: RightPanelHostProps) {
  // WP12 — open files live in PER-PANE TAB STRIPS (EditorSplit owns the pane model;
  // each pane has its own tab strip + open-file set). The open seams (finder, tree,
  // diff "Open", WP7 search) call `openFile`, which drives EditorSplit via this
  // imperative handle → the FOCUSED pane's open-or-activate. `activePath` mirrors the
  // focused pane's active file here only so the FileTree can highlight the open file.
  const editorSplitRef = useRef<EditorSplitHandle>(null);
  const [activePath, setActivePath] = useState<string | null>(null);

  // QoL-WP5 — the FileTree's imperative handle (⌘N → open its inline new-file input)
  // + the file pending a delete-confirm (null = no dialog). The create flow lives in
  // FileTree (the inline input); RightPanelHost owns the collision check + write_file +
  // open + tree refresh, and the delete flow's confirm + delete_file + tab teardown.
  const fileTreeRef = useRef<FileTreeHandle>(null);
  const [pendingDelete, setPendingDelete] = useState<string | null>(null);
  // QoL-WP5b — the FOLDER pending a delete-confirm (null = no dialog). Carries the
  // descendant count (resolved by FileTree from its fs_tree entries) so the stronger
  // confirm can show the blast radius.
  const [pendingDeleteFolder, setPendingDeleteFolder] = useState<{
    path: string;
    count: number;
  } | null>(null);
  // M16.5 WP5 (5.2) — a failed delete / trash, shown inline above the tree until dismissed
  // or the next delete is requested (SURFACE-2026-06-30-FILE-OP-ERROR-SURFACE). Before this
  // the failure reached only the console, so a failed delete looked like nothing happened.
  const [fileOpError, setFileOpError] = useState<string | null>(null);

  // QoL-WP1 — register this workspace's unsaved-doc probe with App's close guard. The
  // probe reads the editor's live dirty count at call time (the close handler invokes it
  // on an ×-click). Registered on mount, cleared on unmount so a closed workspace's
  // stale probe never lingers. `registerDirtyProbe` is identity-stable in App (useCallback)
  // so this effect runs once per workspace.
  useEffect(() => {
    if (!registerDirtyProbe) return;
    registerDirtyProbe(
      workspaceId,
      () => editorSplitRef.current?.dirtyDocCount() ?? 0,
    );
    return () => registerDirtyProbe(workspaceId, null);
  }, [workspaceId, registerDirtyProbe]);

  // WP5 Phase 2 (rework) — the tri-state PiP mode (Off/On/Auto), the single user-facing
  // control. The icon button cycles it; the View-menu radio also sets it. The backend is the
  // source of truth, so a menu/other-surface change reflects here too.
  //
  // ⚠️ Read through the SEAM, not inline. This component is mounted once per workspace and
  // never unmounted, so the previous inline `useState` + `pip_get_mode` fetch + `listen`
  // meant N redundant IPC fetches and N live subscriptions for one app-global value, growing
  // with every open workspace. `usePipMode` collapses that to one fetch and one listener.
  // (`SURFACE-2026-06-27-QUALITY-WP5-PIPMODE-STATE-DUP-PER-WORKSPACE`.)
  //
  // ⚠️ **This one-listener rule is about APP-GLOBAL values, and does NOT extend to
  // `fs-change`** (clarified 2026-08-18, paydown WP3, where it was filed as a contradiction
  // and refuted). `fs-change` is a PER-WORKSPACE broadcast: every consumer filters with
  // `appliesToWorkspace`, so the three live listeners (this file, `DocsPanel`,
  // `recycleSession`) are correct — each wants a different subset for a different workspace.
  // Collapsing them would mean routing one subscription's payload to N unrelated consumers.
  // The discriminator is CARDINALITY: one value for the whole app → one listener; one event
  // per workspace → one listener per interested consumer.
  const pipMode = usePipMode();

  // WP6 — whether the Cmd+P fuzzy file-finder overlay is open.
  // F-a WP3 P3.4 — whether this project has a non-empty unsent draft. Drives the Prompt tab
  // indicator. Updated by PromptPanel from inside its write funnel, so the value can never
  // disagree with what was actually persisted.
  //
  // ⚠️ SEEDED FROM STORAGE, not `false`. Starting at `false` made the indicator correct only
  // AFTER the child's effect had run — so the very first paint of a workspace with unsent
  // work showed no dot, which is exactly the case the indicator exists for. It also made the
  // tab unassertable in a server render (effects do not run), which is how the gap surfaced:
  // a parsed-DOM test replaced a source-text guard at code review and immediately failed.
  // The lazy initializer reads the same key `PromptPanel` seeds its buffer from.
  const [hasDraft, setHasDraft] = useState(() => loadDraft(projectPath) !== "");
  const [finderOpen, setFinderOpen] = useState(false);

  // WP7 — the match to scroll-to + highlight in the editor after a search-result
  // open (null for a plain open via the finder/tree/diff). Threaded to EditorPanel.
  const [highlightTarget, setHighlightTarget] =
    useState<HighlightTarget | null>(null);

  // WP7 — project-search QUERY overlay state. `searchOpen` toggles the overlay; the
  // last query lives HERE (lifted) so re-opening ⌘⇧F restores it. RESULTS do NOT live
  // here — they render into the "Find Results" editor tab (the WP12 synthetic-tab seam),
  // which is persistent across re-opens so the operator can click through many matches.
  const [searchOpen, setSearchOpen] = useState(false);

  // WP13 — mirror "an overlay is open" into a ref so the capture-phase keydown listener
  // (registered once on [visible]) can read the CURRENT value without re-registering on
  // every overlay toggle. Used to suppress ⌘W while the finder/search overlay covers the
  // editor (closing a hidden tab would be surprising — cf. the wp6 overlay shadowing nit).
  const overlayOpenRef = useRef(false);
  useEffect(() => {
    overlayOpenRef.current = finderOpen || searchOpen;
  }, [finderOpen, searchOpen]);
  const [searchQuery, setSearchQuery] = useState<SearchQuery>({
    pattern: "",
    regex: false,
    caseSensitive: false,
    wholeWord: false,
  });
  const [searchError, setSearchError] = useState<string | null>(null);

  // WP7 Phase 3 — the replacement text (lifted, persists across re-opens) + the last
  // search's counts (drives the Replace-All gate + the confirm's blast-radius message) +
  // whether the Replace-All confirm dialog is open. Counts are null until a search runs.
  const [replacement, setReplacement] = useState("");
  const [lastCounts, setLastCounts] = useState<{
    matches: number;
    files: number;
  } | null>(null);
  const [replaceConfirmOpen, setReplaceConfirmOpen] = useState(false);

  // WP7 — the Find Results tab's current buffer-line → match map. A click in the
  // synthetic tab reports a 1-based buffer line; `findResultsLineMap.current[line - 1]`
  // resolves it to the {file, match} to open. Held in a ref (not state) because the
  // synthetic tab's click callback is registered ONCE (on first addSynthetic) and must
  // read the LATEST map after a re-search without re-registering. null on non-match lines.
  const findResultsLineMap = useRef<(FlatMatch | null)[]>([]);
  // Whether the "find-results" synthetic tab has been created this session (addSynthetic
  // registers the click callback only on first add; later searches just replace content).
  const findResultsAdded = useRef(false);
  // M16.5 WP6 — what the Find Results tab is showing, so its hover Replace buttons act on
  // the results ON SCREEN: the buffer (for re-rendering the buttons when the replacement
  // text changes) and the query that PRODUCED it (not the live query field, which the
  // operator may have edited since). Null until the first search.
  const findResultsShown = useRef<{
    buffer: FindResultsBuffer;
    query: SearchQuery;
  } | null>(null);
  // A per-row replace is in flight: further clicks are ignored until its re-search lands,
  // so a double click cannot fire the same row twice.
  const rowReplaceBusy = useRef(false);

  // WP10 — whether the FileTree left rail is collapsed (to a strip) to reclaim the
  // editor's horizontal width in the 50/50 split. State lives here so it persists
  // across center-stage switches (the panels-stay-mounted rule). Default expanded.
  const [treeCollapsed, setTreeCollapsed] = useState(false);

  // WP11 — bumped on each successful editor save so the FileTree re-fetches the
  // git-status map (a save changes the file's status). Passed down to FileTree;
  // the EditorSplit's onSaved callback increments it. (No live watcher — the refresh
  // is on tree-load + on-save only, per the M2 scope; the Phase-2 notify watcher is
  // the deferred real-time path.)
  const [gitStatusRefreshKey, setGitStatusRefreshKey] = useState(0);

  // QoL-WP0 — bumped on every `fs-change` event for THIS workspace that touched a
  // tree-visible path (an external on-disk create/remove/rename/modify caught by the
  // backend notify watcher). Passed to FileTree, which re-walks `fs_tree` on the bump so
  // the rail reflects on-disk reality without a manual collapse/expand.
  const [fsTreeRefreshKey, setFsTreeRefreshKey] = useState(0);
  useEffect(() => {
    // M17 WP6 — no local watcher runs for a remote workspace (`useWorkspaceStatus` skips
    // `workspace_watch_start`), and its tree/editor are absent, so there is nothing to refresh.
    if (!workspaceSurfaces(projectPath, workspaceAgent).fsWatch) return;
    let unlisten: (() => void) | undefined;
    let cancelled = false;
    // The `cancelled`-flag guard is the StrictMode async-listen lesson: the effect's
    // cleanup can run before the `listen()` promise resolves; without the flag the
    // first subscription's unlisten is never captured → a double listener.
    void listen<FsChange>(FS_CHANGE_EVENT, (event) => {
      // Only act on changes for THIS workspace (the watcher tags each event with its
      // workspace_id). Other workspaces' events are ignored here.
      if (!appliesToWorkspace(event.payload, workspaceId)) return;
      const { paths, git_meta } = event.payload;
      // WP9 — two independent signals from one event:
      //  - a tree-visible path changed → re-walk the tree AND re-fetch git status.
      //  - git_meta (a `.git/` index/HEAD/refs write: `git add`/commit/stash/checkout
      //    that flips status with no worktree edit) → re-fetch git status ONLY, never a
      //    tree re-walk (the `.git/` exclusion that guards against a re-walk storm stays;
      //    we route the meta signal past it instead of suppressing it). This fixes the
      //    stale-badge-until-remount bug: a pure `git add` now refreshes the indicator.
      if (paths.length > 0) setFsTreeRefreshKey((k) => k + 1);
      if (paths.length > 0 || git_meta) setGitStatusRefreshKey((k) => k + 1);
      // QoL-WP0 Phase 3 — also live-reload any OPEN editor doc whose file changed on
      // disk (reuse via the same single per-workspace listener instead of a second one
      // in EditorSplit). `checkDiskForPaths` re-stats only the changed paths that are
      // open, then reload-when-clean / conflict-when-dirty via the existing seam. Only
      // real `paths` are relevant here — a git-meta-only event has none.
      if (paths.length > 0) editorSplitRef.current?.checkDiskForPaths(paths);
    }).then((fn) => {
      if (cancelled) {
        fn();
        return;
      }
      unlisten = fn;
    });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, [workspaceId, projectPath, workspaceAgent]);

  // WP11 Part C — the user-adjustable file-tree rail width (drag handle below).
  // Seeded from localStorage (default 299, the Part-A CSS value); applied as an
  // inline style overriding the CSS default. State lives here so it persists across
  // center-stage switches (panels-stay-mounted). The drag's start x + start width are
  // held in a ref so the document mousemove handler reads them without re-binding.
  const [railWidth, setRailWidth] = useState<number>(loadRailWidth);
  const railDragRef = useRef<{ startX: number; startWidth: number } | null>(
    null,
  );

  // M6 WP3 (back-loop fix) — track the live right-panel width so the APPLIED rail
  // width can be capped to a fraction of it. At the 3:1 split the right panel is
  // ~¼ of the workspace (~320px); the stored ~299px rail would otherwise crowd the
  // editor into an unusable sliver. We cap the applied width (via effectiveRailWidth)
  // WITHOUT mutating the stored/dragged `railWidth`, so widening the panel (2:2/1:3
  // or a window resize) restores exactly the user's chosen width. A ResizeObserver
  // on `.workspace-right` keeps `panelWidth` current across split-ratio changes,
  // window resizes, and center-stage switches.
  const rightHostRef = useRef<HTMLDivElement>(null);
  const [panelWidth, setPanelWidth] = useState<number>(0);
  useEffect(() => {
    const host = rightHostRef.current;
    if (!host) return;
    setPanelWidth(host.getBoundingClientRect().width);
    const obs = new ResizeObserver((entries) => {
      for (const e of entries) setPanelWidth(e.contentRect.width);
    });
    obs.observe(host);
    return () => obs.disconnect();
  }, []);
  const appliedRailWidth = effectiveRailWidth(railWidth, panelWidth);

  // Begin a rail-resize drag: record the start point + width, then track the pointer
  // on the document (so the drag continues even if the cursor leaves the thin handle)
  // until mouseup, which persists the final width. Clamped live so the rail can't be
  // dragged past its bounds.
  const onRailResizeStart = (e: ReactMouseEvent) => {
    e.preventDefault();
    railDragRef.current = { startX: e.clientX, startWidth: railWidth };
    const onMove = (ev: MouseEvent) => {
      const drag = railDragRef.current;
      if (!drag) return;
      setRailWidth(
        clampRailWidth(drag.startWidth + (ev.clientX - drag.startX)),
      );
    };
    const onUp = () => {
      railDragRef.current = null;
      document.removeEventListener("mousemove", onMove);
      document.removeEventListener("mouseup", onUp);
      // Persist the final width (read from state via the functional updater so we
      // store the latest clamped value, not a stale closure capture).
      setRailWidth((w) => {
        saveRailWidth(w);
        return w;
      });
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
  };

  // Which right-half panel is front. Direct-select via tabs + ⌘⇧ chords. Both panels
  // stay mounted (display:none toggle) so each keeps its state across switches.
  //
  // ⚠️ `null` means "the user has not chosen a panel yet" — it is NOT the same as
  // defaulting to a value here. The workflow gate resolves ASYNCHRONOUSLY (the seam hook
  // returns `false` until its seed lands), so a hardcoded initial panel would be computed
  // against a gate value that is merely not-yet-known. With `null`, the default is derived
  // below once the gate is actually known, and the first explicit `setPanel` — tab click or
  // ⌘⇧ chord — pins it for the rest of the session.
  const [storedPanel, setPanel] = useState<RightPanel | null>(null);

  // M11 WP2 — THE workflow-features gate. Read through the seam hook and nowhere else:
  // a second call site would be a second source of truth that never re-syncs on the
  // broadcast (the M10.9 contract, enforced by the OFF-invariant guard's bypass scan).
  // Defaults `false` until the async seed resolves, so the Docs tab never flashes on.
  // M18 WP4 — and the funnel's host input (the same store `Workspace` reads; local = no IPC).
  const workspaceHost = useHostSubstrate(projectPath);
  const workflowFeaturesEnabled = isWorkflowApplicable(
    useWorkflowFeaturesEnabled(),
    workspaceProfile,
    workspaceHost,
    workspaceAgent,
  );

  // Latest-ref so the capture-phase keydown listener — registered once on [visible] with
  // an identity-stable dep array — reads the CURRENT gate rather than stale-closing over
  // its value at registration time. Same pattern as `overlayOpenRef` / `terminalsRef`
  // above. Without this, toggling the gate would not affect ⌘⇧K until the next re-register.
  const workflowFeaturesEnabledRef = useRef(workflowFeaturesEnabled);
  useEffect(() => {
    workflowFeaturesEnabledRef.current = workflowFeaturesEnabled;
  }, [workflowFeaturesEnabled]);

  // M17 WP6 — THE workspace-kind funnel (`state/workspaceSurfaces.ts`). A remote workspace has no
  // editor, diff, second terminal, file tree, finder, search, launchers or local fs watcher: each
  // site below consults this and renders / does NOTHING when its surface is absent. It sits BESIDE
  // the gate above, never inside it (no gate read flows through it). Mirrored into a ref for the
  // capture-phase keydown listener, like the gate.
  const surfaces = workspaceSurfaces(projectPath, workspaceAgent);
  const surfacesRef = useRef(surfaces);
  useEffect(() => {
    surfacesRef.current = surfaces;
  }, [surfaces]);
  // The notice callback, latest-ref'd for the same once-registered listener.
  const onSurfaceUnavailableRef = useRef(onSurfaceUnavailable);
  useEffect(() => {
    onSurfaceUnavailableRef.current = onSurfaceUnavailable;
  }, [onSurfaceUnavailable]);

  // M11 WP2 (decision D3) — reconcile a panel that is ALREADY front against the gate.
  //
  // `selectPanel` guards transitions INTO a panel; it never re-examines the current one.
  // The gate is runtime-toggleable (⌘, Settings), so a user can sit on Docs and then turn
  // the gate off — leaving the stored `panel` as "docs" with nothing to correct it. The
  // type system cannot catch that (the value is already in `useState`, so no assignment
  // type-checks), which is why it needs an explicit reconciliation and a behavioral test.
  //
  // DERIVED DURING RENDER, not synced in an effect. `reconcilePanel` is a pure function of
  // (stored panel, gate), so the corrected value can simply be COMPUTED — no second state,
  // no `setPanel` inside an effect. That matters beyond style: a state-sync effect here
  // would fire an extra render pass on every gate change (the cascading-render the
  // react-hooks lint rule flags), and would briefly render the dead "docs" panel before
  // correcting it. Deriving closes that window entirely — the gated panel is never
  // rendered front, not even for one frame.
  //
  // `storedPanel` remains the write target (`setPanel`); `panel` is what the UI reads.
  //
  // M11 WP3 (operator decision, 2026-08-02) — an unchosen panel (`null`) resolves to
  // `defaultPanel(gate)`: **Docs** when workflow features are on, Editor when off. Folding
  // this into the SAME derivation is what makes it correct across an async gate: the
  // default is recomputed when the gate seed lands, so a workspace opened before the seed
  // resolves still lands on Docs rather than being stuck on a default chosen too early.
  const panel = reconcilePanel(
    storedPanel ?? defaultPanel(workflowFeaturesEnabled, surfaces),
    workflowFeaturesEnabled,
    surfaces,
  );
  // M16 WP2 — what the tab-row "Open in default app" button acts on (null = disabled).
  const defaultAppTarget = defaultAppTargetFor(panel, activePath);

  // M9 WP2.5 — report the ACTIVE CONTEXT (workspace + right-panel surface) to the
  // backend so native-signal rows (focus/blur, keystrokes) attribute correctly. This
  // RightPanelHost owns BOTH the workspace identity AND the active surface, so it is the
  // single emitter: fire whenever THIS workspace is the visible/center-staged tab and
  // its surface changes. A center-stage SWITCH makes the newly-focused workspace's host
  // `visible` → this fires with its current surface (covers OQ1's workspace-switch case);
  // a surface SWITCH while visible fires with the new surface (OQ4). Not gated here — the
  // backend gates the WRITES this context feeds; setting the context is always cheap.
  useEffect(() => {
    if (!visible) return; // only the center-staged workspace defines the active context.
    void invoke("time_set_active_context", {
      workspaceId,
      surface: panel,
      cwd: projectPath,
    }).catch((e) => {
      // Best-effort telemetry attribution — never disrupt the UI on a failed report.
      console.error("[claudesk] time_set_active_context failed:", e);
    });
  }, [visible, panel, workspaceId, projectPath]);

  // M6 WP11 — the right-panel TERMINAL LIST (N terminals per workspace). Seeded with one
  // terminal (`-term-0`); open/switch/close drive the pure terminalList reducer ops. All
  // entries stay MOUNTED (display:none for the non-active one) so each shell + scrollback
  // survives switching terminals AND switching the right panel away. Closing a terminal
  // removes its entry → its TerminalPane unmounts → XtermPane reaps the PTY (cc_kill).
  // Ephemeral (plan decision 3): a fresh workspace always seeds one terminal; nothing is
  // persisted across restart. `workspaceId` is identity-stable, so this seeds once.
  const [terminals, setTerminals] = useState(() =>
    initialTerminalList(workspaceId),
  );
  // F-a WP4 — the Prompt panel's send handler, handed up via `onRegisterSend`.
  //
  // ⚠️ A REF, NOT STATE, and the registrar is `useCallback`-stable with no deps. The keydown
  // listener below is registered once on `[visible]`; if this were state, every registration
  // would re-run the whole listener effect, and if the registrar's identity changed the panel's
  // registering effect would re-fire on every parent render.
  const promptSendRef = useRef<((mode: SendMode) => void) | null>(null);
  // ⌘⇧O focus request (companion inbox 2026-12-15): bumped on EVERY ⌘⇧O so the Prompt panel
  // focuses its editor (caret at the end) even when it was already front — the panel switch
  // alone moves focus only on the not-front → front edge. See `PromptPanel`'s `focusRequest`.
  const [promptFocusRequest, setPromptFocusRequest] = useState(0);
  const registerPromptSend = useCallback(
    (send: ((mode: SendMode) => void) | null) => {
      promptSendRef.current = send;
    },
    [],
  );
  // THE panel-select, shared by the ⌘⇧E/⌘⇧D/⌘⇧T/⌘⇧O chords and the companion link's "front the
  // Prompt" (M21 WP4), so the phone's ⌘⇧O and the Mac's cannot drift. The focus request rides the
  // same batch as the panel switch, so the panel reads it in the commit that shows its slot (a
  // focus on a still-hidden slot would be a silent no-op).
  // `takeFocus: false` (the link, while the operator types elsewhere) shows the tab and moves no
  // focus: no request, and `quietFrontRef` stops the Prompt's focus-on-front.
  const quietFrontRef = useRef(false);
  const showPanel = useCallback((target: RightPanel, takeFocus = true) => {
    setPanel((cur) =>
      selectPanel(
        cur,
        target,
        workflowFeaturesEnabledRef.current,
        surfacesRef.current,
      ),
    );
    if (target === "prompt" && takeFocus) setPromptFocusRequest((n) => n + 1);
  }, []);
  // M21 WP4 — the Prompt panel's companion handle (null until its lazy view exists).
  const promptCompanionRef = useRef<PromptCompanionHandle | null>(null);
  const registerPromptCompanion = useCallback(
    (h: PromptCompanionHandle | null) => {
      promptCompanionRef.current = h;
    },
    [],
  );

  // ⚠️ Mirror the front-panel into a ref for the SAME reason: the send chords must fire ONLY
  // when the Prompt panel is the front panel. Without this scoping, ⌘↵ anywhere in the right
  // half would fire a send the operator cannot see — and `injectCommand` has no undo.
  const panelRef = useRef(panel);
  useEffect(() => {
    panelRef.current = panel;
  }, [panel]);

  // The companion link's copy of the front tab (`focus.right_tab`, and what refuses
  // `keys {panel: "right"}`). A layout effect: written in the commit that shows the tab, so with
  // `frontPrompt`'s flushSync it is current before that request is answered.
  useLayoutEffect(() => setRightTab(workspaceId, panel), [workspaceId, panel]);

  // M21 WP4 — the companion link's handles on this right half (arch §F), registered for the
  // workspace's lifetime. Everything goes through the panels' own paths: the Prompt's handle (its
  // view's transactions and its ⌘↵ send), the shared `showPanel` (⌘⇧O), the active terminal's
  // `scrollLines`. Read through refs, so one registration serves every later request.
  const visibleRef = useRef(visible);
  useEffect(() => {
    visibleRef.current = visible;
  }, [visible]);
  useEffect(() => {
    const loading: Refusal = {
      code: "surface_absent",
      message: "The Prompt panel is still loading. Try again in a moment.",
    };
    return registerPanelTargets(workspaceId, {
      deliverText: (text) => {
        const h = promptCompanionRef.current;
        if (!h) return loading;
        h.deliverText(text);
        return null;
      },
      promptKeys: (keys) => {
        const h = promptCompanionRef.current;
        if (!h) return loading;
        return h.keys(keys)
          ? null
          : { code: "internal", message: "Claudesk did not recognise a key." };
      },
      sendPrompt: async () => {
        const h = promptCompanionRef.current;
        if (!h) return loading;
        const why = await h.sendPrompt();
        return why === null ? null : { code: "surface_absent", message: why };
      },
      frontPrompt: (takeFocus) => {
        // flushSync runs the commit AND its effects, so the ref covers exactly this switch.
        quietFrontRef.current = !takeFocus;
        flushSync(() => showPanel("prompt", takeFocus));
        quietFrontRef.current = false;
      },
      showDocs: () => {
        // `selectPanel`'s own availability question, asked first so a refusal is spoken: a
        // no-op select would otherwise answer ok with nothing shown.
        if (
          !availablePanels(
            workflowFeaturesEnabledRef.current,
            surfacesRef.current,
          ).includes("docs")
        )
          return {
            code: "surface_absent",
            message: "This workspace has no Docs tab right now.",
          };
        // As `frontPrompt`: `rightTab` must be current before this is answered.
        flushSync(() => showPanel("docs"));
        return null;
      },
      scrollRight: (lines) => {
        const off: Refusal = {
          code: "surface_absent",
          message:
            "That workspace is not on screen, so its right panel cannot scroll. Focus it first.",
        };
        if (!visibleRef.current) return off;
        const front = panelRef.current;
        let moved = false;
        if (front === "prompt")
          moved = promptCompanionRef.current?.scroll(lines) ?? false;
        else if (front === "terminal") {
          const t =
            terminalPaneRef && "current" in terminalPaneRef
              ? terminalPaneRef.current
              : null;
          const r = t?.scroll(lines);
          // The right terminal is a shell (normal buffer). A full-screen program running in it
          // (an editor, a pager) takes wheel events, which would need that terminal's own session:
          // refused in plain words rather than half-done.
          if (r?.kind === "wheel" || r?.kind === "refuse")
            return {
              code: "surface_absent",
              message:
                "The program in that terminal handles its own scrolling; scroll it there.",
            };
          moved = r?.kind === "moved";
        } else
          moved = scrollSlot(
            document.getElementById(`panel-${front}-${workspaceId}`),
            lines,
          );
        return moved
          ? null
          : { code: "surface_absent", message: NOTHING_TO_SCROLL };
      },
    });
  }, [workspaceId, showPanel, terminalPaneRef]);

  // M6 WP11 — mirror the terminal list into a ref so the capture-phase keydown listener
  // (registered once on [visible]) can read the CURRENT list (for the scoped-⌘W can-close
  // decision) without re-registering on every list change. Same pattern as overlayOpenRef.
  const terminalsRef = useRef(terminals);
  useEffect(() => {
    terminalsRef.current = terminals;
  }, [terminals]);
  // Open a new terminal (＋ / ⌘T). No-op at MAX_TERMINALS (the reducer guards; the ＋ is
  // also disabled). Flips the panel to terminal so the new one is visible + focusable.
  // `useCallback`-stable (deps: only `workspaceId`, itself identity-stable) so BOTH the ＋
  // button AND the ⌘T keydown branch share this ONE impl — the keydown listener can list it
  // as a dep without re-registering on every render (resolves the WP11 HANDLER-BRANCH-
  // DUPLICATION finding: the open/close bodies were previously re-inlined in the keydown
  // branches to dodge non-stable deps, which duplicated the logic across the file).
  const addTerminal = useCallback(() => {
    setPanel((cur) =>
      selectPanel(
        cur,
        "terminal",
        workflowFeaturesEnabledRef.current,
        surfacesRef.current,
      ),
    );
    setTerminals((s) => openTerminal(s, workspaceId));
  }, [workspaceId]);
  // Close a terminal (its ✕ / scoped ⌘W). Disallowed for the last one (the reducer + the UI
  // both guard). Unmounting its pane reaps the shell; the reducer reactivates a sibling.
  // `useCallback`-stable (no deps) — shared by the ✕ button and the scoped-⌘W keydown branch.
  const closeTerminalById = useCallback(
    (id: string) => setTerminals((s) => closeTerminal(s, id)),
    [],
  );
  // Switch the active/front terminal (a tab click).
  const switchTerminalTo = (id: string) =>
    setTerminals((s) => switchTerminal(s, id));

  // Open a file into the editor: add-or-activate its TAB (WP12) + flip the editor
  // panel to the front. Shared by the Cmd+P finder, the file tree, the diff panel's
  // "Open", and (WP7) a project-search result.
  //
  // WP7 — the optional `target` carries a search match's line + char range; when
  // present the active tab's EditorPanel scrolls to + selects it after the file loads.
  // The finder/tree/diff callers pass no target (backward-compatible — a plain open
  // clears any prior highlight so a subsequent plain open doesn't re-scroll). Per-tab
  // panes (WP3c reused per tab) live inside each EditorPanel; opening an already-open
  // file activates its existing tab (no duplicate) — this also realizes the deferred
  // SURFACE-2026-06-20-WP3C-INDEPENDENT-FILE-SPLIT (each tab is its own file).
  const openFile = (path: string, target: HighlightTarget | null = null) => {
    // M17 WP6 — no editor on a remote workspace: opening a file there is not a thing.
    if (!surfaces.editor) return;
    setHighlightTarget(target);
    setPanel((cur) =>
      selectPanel(
        cur,
        "editor",
        workflowFeaturesEnabledRef.current,
        surfacesRef.current,
      ),
    );
    editorSplitRef.current?.openFile(path);
  };

  // QoL-WP5 — create a new file (called by the FileTree inline input). Validate the
  // name (proposeNewFilePath: single segment, no separator/escape), reject a collision
  // (don't clobber an existing file), then write_file an EMPTY buffer, open it into the
  // focused pane, and bump fsTreeRefreshKey for an immediate tree refresh (the WP0
  // watcher would also catch it, but the explicit bump avoids debounce lag). Returns an
  // error string for the input to show inline, or null on success. IPC errors surface
  // (never swallowed — the WP6 lesson). QoL-WP5b: `dir` is the project-relative dir to
  // create in (null = the workspace root, the WP5 behavior); the backend's existing-parent
  // `resolve_within` guard already accepts any subpath under an existing dir — no nested
  // (`mkdir -p`) create, matching the no-separator name rule.
  // QoL-WP5b P3: `allowNested` — a `/`-bearing name (`sub/x.txt`) creates the intermediate
  // dirs via `create_dir` (mkdir -p) before the write, so the user can create a file in a
  // not-yet-existing folder. A single-segment name keeps the Phase-1 behavior.
  const createFile = (
    name: string,
    existingPaths: string[],
    dir: string | null,
  ): Promise<string | null> => {
    const proposed = proposeNewFilePath(dir, name, /* allowNested */ true);
    if (!proposed.ok) return Promise.resolve(proposed.reason);
    if (collides(proposed.path, existingPaths)) {
      return Promise.resolve(`${proposed.path} already exists.`);
    }
    // mkdir -p the file's parent if the name was nested (a no-op for a root/existing-dir
    // file — create_dir is idempotent). Then write the empty file + open it.
    const slash = proposed.path.lastIndexOf("/");
    const parent = slash === -1 ? null : proposed.path.slice(0, slash);
    const ensureParent = parent
      ? invoke<void>("create_dir", { root: projectPath, path: parent })
      : Promise.resolve();
    return ensureParent
      .then(() =>
        invoke<void>("write_file", {
          root: projectPath,
          path: proposed.path,
          contents: "",
        }),
      )
      .then(() => {
        openFile(proposed.path);
        setFsTreeRefreshKey((k) => k + 1);
        return null;
      })
      .catch((e: unknown) => String(e));
  };

  // QoL-WP5b P3 — create a new FOLDER (called by the FileTree inline input in folder mode).
  // Validate the path (proposeNewDirPath), then create_dir (mkdir -p, idempotent) and bump
  // the tree refresh so the folder appears. Returns an inline error string or null. No
  // openFile (a folder isn't an editor doc); no collision guard (create_dir is idempotent).
  const createDir = (
    name: string,
    dir: string | null,
  ): Promise<string | null> => {
    const proposed = proposeNewDirPath(dir, name);
    if (!proposed.ok) return Promise.resolve(proposed.reason);
    return invoke<void>("create_dir", {
      root: projectPath,
      path: proposed.path,
    })
      .then(() => {
        setFsTreeRefreshKey((k) => k + 1);
        return null;
      })
      .catch((e: unknown) => String(e));
  };

  // QoL-WP5 — a delete ✕ was clicked in the FileTree: open the confirm (the actual
  // delete happens on confirm in onDeleteConfirm). Held as the pending path.
  const requestDeleteFile = (path: string) => {
    setFileOpError(null);
    setPendingDelete(path);
  };

  // The delete-confirm resolved. On "delete": delete_file, then close any open tab(s)
  // for it across all panes (the file is gone) and bump the tree refresh. On "cancel":
  // change nothing. A failed delete is shown inline above the tree (`fileOpError`, M16.5
  // WP5) and logged. The confirm covered the dirty-tab data-loss case.
  const onDeleteConfirm = (choice: DeleteFileChoice) => {
    const path = pendingDelete;
    setPendingDelete(null);
    if (choice !== "delete" || !path) return;
    void invoke<void>("delete_file", { root: projectPath, path })
      .then(() => {
        editorSplitRef.current?.closeTabsForPath(path);
        setFsTreeRefreshKey((k) => k + 1);
      })
      .catch((e: unknown) => {
        // Surface the failure rather than swallow it; the tree stays as-is.
        console.error(`delete_file failed for ${path}:`, e);
        setFileOpError(`Could not delete ${path}: ${String(e)}`);
      });
  };

  // QoL-WP5b — a folder delete ✕ was clicked: open the stronger confirm (the actual
  // recursive trash happens on confirm). FileTree resolves the descendant count.
  const requestDeleteFolder = (path: string, count: number) => {
    setFileOpError(null);
    setPendingDeleteFolder({ path, count });
  };

  // The folder-delete confirm resolved. On "delete": trash_path (recoverable — moves the
  // whole subtree to the macOS Trash, NOT a hard remove_dir_all), then close every open
  // tab UNDER the deleted dir across all panes (prefix match) and bump the tree refresh.
  // On "cancel": change nothing. A failed trash is shown inline above the tree, like the
  // single-file delete; the tree stays as-is.
  const onDeleteFolderConfirm = (choice: DeleteFileChoice) => {
    const target = pendingDeleteFolder;
    setPendingDeleteFolder(null);
    if (choice !== "delete" || !target) return;
    void invoke<void>("trash_path", { root: projectPath, path: target.path })
      .then(() => {
        editorSplitRef.current?.closeTabsUnderPath(target.path);
        setFsTreeRefreshKey((k) => k + 1);
      })
      .catch((e: unknown) => {
        console.error(`trash_path failed for ${target.path}:`, e);
        setFileOpError(
          `Could not move ${target.path} to the Trash: ${String(e)}`,
        );
      });
  };

  // WP7 — a search returned results: render them into the "Find Results" synthetic tab
  // (the WP12 seam). The buffer text + the click-line→match map come from the pure
  // `formatFindResults`. On the FIRST search we create the tab and register a click
  // callback that resolves the clicked buffer line against `findResultsLineMap.current`
  // (the ref so later searches don't need to re-register); subsequent searches just
  // replace the tab's content + the map. Opening a match drives the same open-at-match
  // highlight path as the finder/tree (`openFile(path, target)`). The query overlay
  // STAYS open after a search (WP7 Phase 3) so Replace All is reachable; Esc closes it.
  const handleSearchResults = (results: FileMatches[], query: SearchQuery) => {
    const buffer = formatFindResults(results, query);
    findResultsLineMap.current = buffer.lineMap;
    findResultsShown.current = { buffer, query };
    setPanel((cur) =>
      selectPanel(
        cur,
        "editor",
        workflowFeaturesEnabledRef.current,
        surfacesRef.current,
      ),
    );
    if (!findResultsAdded.current) {
      editorSplitRef.current?.addSynthetic(
        "find-results",
        "Find Results",
        (bufferLine) => {
          const hit = findResultsLineMap.current[bufferLine - 1];
          if (hit) openFile(hit.file, matchTargetFor(hit.match));
        },
      );
      findResultsAdded.current = true;
    }
    // Content + the matched-text highlights together — the tab marks each hit like
    // Sublime's Find Results (WP7 verify-human fix).
    renderFindResults();
    // Record the counts so Replace All can gate on "a search found matches" and the
    // confirm can show the blast radius. (WP7 Phase 3.)
    setLastCounts({ matches: totalMatchCount(results), files: results.length });
    // KEEP the overlay open (WP7 Phase 3): the operator may now Replace All on these
    // results, which lives in the overlay. The results are in the tab behind it; Esc /
    // backdrop closes the overlay to read them full-screen. (Supersedes the Phase-2
    // close-on-search detail, which predated the in-overlay Replace control.)
  };

  // M16.5 WP6 — (re)render the Find Results tab: its text + hit marks + one hover Replace
  // button per file header / match row. The buttons' tooltips name the CURRENT replacement
  // text, so this also re-runs when that text changes (effect below).
  const renderFindResults = () => {
    const shown = findResultsShown.current;
    if (!shown) return;
    editorSplitRef.current?.setSyntheticContent(
      "find-results",
      shown.buffer.text,
      shown.buffer.highlights,
      replaceLineActions(shown.buffer.replaceTargets, replacement, (t) =>
        replaceFromResultsRef.current(t),
      ),
    );
  };
  useEffect(() => {
    renderFindResults();
    // Only the replacement text changes the buttons between searches; a search re-renders
    // through handleSearchResults.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [replacement]);

  // M16.5 WP6 — a hover Replace button in Find Results was clicked: replace that one match
  // or every match in that file, using the query the shown results came from and the
  // current replacement text. No confirm: the row (or file group) on screen IS the blast
  // radius. Then ALWAYS re-run the search with that query (WBS 6.3), success or refusal, so
  // a replaced row drops out and cannot be replaced twice, and counts match the disk. A
  // failure (a stale row, a write error) opens the overlay so its inline error row shows.
  const replaceFromResults = (target: ReplaceTarget) => {
    const shown = findResultsShown.current;
    if (!shown || rowReplaceBusy.current) return;
    rowReplaceBusy.current = true;
    const query = toWireQuery(shown.query);
    const fail = (prefix: string) => (e: unknown) => {
      setSearchError(`${prefix}: ${String(e)}`);
      setSearchOpen(true);
    };
    setSearchError(null);
    void invoke("project_replace", {
      root: projectPath,
      query,
      replacement,
      scope: scopeFor(target),
    })
      .catch(fail("Replace failed"))
      .then(() =>
        invoke<FileMatches[]>("project_search", { root: projectPath, query }),
      )
      .then((r) => handleSearchResults(r, shown.query))
      .catch(fail("Search failed"))
      .finally(() => {
        rowReplaceBusy.current = false;
      });
  };
  // The buttons are built once per render of the tab; they call through this ref so a
  // click always runs the latest closure (current replacement, current projectPath).
  const replaceFromResultsRef = useRef(replaceFromResults);
  useEffect(() => {
    replaceFromResultsRef.current = replaceFromResults;
  });

  // WP7 Phase 3 — "Replace All" pressed: open the confirm (blast-radius counts). The
  // confirm + the project_replace call live here so the overlay stays a thin input.
  const onReplaceAll = () => {
    if (!lastCounts || lastCounts.matches === 0) return; // nothing to replace
    setReplaceConfirmOpen(true);
  };

  // The confirm resolved: on "replace", run the backend project_replace, then re-run the
  // search to refresh the Find Results tab (replaced matches drop out). On "cancel",
  // close the dialog and change nothing. Like the row buttons, it acts on the query that
  // PRODUCED the shown results, never the live field (paydown 2026-11-04 WP7, ruling R1):
  // a row replace re-searches with the shown query and re-enables Replace All while the
  // field may hold an edited, never-searched query. A write/IPC failure surfaces in the overlay's
  // inline error row (never silently swallowed — the WP6 IPC-error lesson).
  //
  // TWO WALKS BY DESIGN: project_replace returns a {files_changed, matches_replaced}
  // summary, but we deliberately DON'T use it to mutate the tab — we re-run the SEARCH,
  // because the tab shows the post-replace *result set* (which rows remain), not just a
  // count. The re-search is the refresh mechanism, and it is best-effort: for this
  // single-user local app a file changing on disk between the replace walk and the
  // re-search walk is not guarded against (acceptable; a live watcher is a deferred
  // backlog item). Surfacing the summary count as a toast would be new UX — intentionally
  // out of scope for v1 (see SURFACE-2026-06-21-QUALITY-WP7-REPLACE-THEN-RESEARCH-TWO-WALKS).
  const onReplaceConfirm = (choice: ReplaceAllChoice) => {
    setReplaceConfirmOpen(false);
    const shown = findResultsShown.current;
    if (choice !== "replace" || !shown) return;
    setSearchError(null);
    const query = toWireQuery(shown.query);
    invoke<{ files_changed: number; matches_replaced: number }>(
      "project_replace",
      { root: projectPath, query, replacement },
    )
      .then(() =>
        // Re-run the search so the tab reflects the post-replace state (the just-replaced
        // matches are gone; any remaining ones stay). Reuses the same result→tab path.
        invoke<FileMatches[]>("project_search", { root: projectPath, query }),
      )
      .then((r) => handleSearchResults(r, shown.query))
      .catch((e: unknown) => setSearchError(`Replace failed: ${String(e)}`));
  };

  // P3 — panel-select hotkeys (⌘⇧E/⌘⇧D/⌘⇧T) AND the ⌘P file-finder, registered as a
  // CAPTURE-phase document listener (WP1 finding: fires before CM6's contentEditable
  // handler, so it works while focus is inside the editor — no per-editor keymap
  // wiring). Gated on `visible` so only the focused workspace's host reacts. ⌘P
  // (bare, no Shift) is distinct from ⌘⇧E/D/T (panelForChord requires Shift), so the
  // two predicates never both fire — see finder/finderChord.ts.
  useEffect(() => {
    if (!visible) return;
    const onKeyDown = (e: KeyboardEvent) => {
      // M17 WP6 — a chord for an ABSENT surface is CONSUMED and answered with one plain-words
      // notice (AC-4): a key that silently did nothing would read as broken. Read from refs so a
      // listener registered once sees the current kind.
      const s = surfacesRef.current;
      const unavailable = (surface: AnnouncedSurface) => {
        e.preventDefault();
        onSurfaceUnavailableRef.current?.(absentSurfaceNotice(surface));
      };
      if (!s.finder && isFinderChord(e)) return unavailable("finder");
      if (!s.projectSearch && isSearchChord(e))
        return unavailable("projectSearch");
      if (!s.fileTree && isNewFileChord(e)) return unavailable("fileTree");
      if (!s.terminal && newTerminalChord(e)) return unavailable("terminal");
      if (isFinderChord(e)) {
        e.preventDefault();
        setFinderOpen((open) => !open); // toggle: re-press closes
        return;
      }
      if (isSearchChord(e)) {
        e.preventDefault();
        setSearchOpen((open) => !open); // WP7 — toggle the Find-in-Files overlay
        return;
      }
      // QoL-WP5 — ⌘N opens the FileTree's inline new-file input (bare ⌘N, disjoint
      // from WP6's ⌘⇧N new-workspace + the ⌘P finder). preventDefault pre-empts any
      // OS "new" binding. Flips to the editor panel so the rail (+ its input) is visible.
      if (isNewFileChord(e)) {
        e.preventDefault();
        setPanel((cur) =>
          selectPanel(
            cur,
            "editor",
            workflowFeaturesEnabledRef.current,
            surfacesRef.current,
          ),
        );
        fileTreeRef.current?.beginNewFile();
        return;
      }
      // M6 WP11 — ⌘T opens a NEW terminal (keyboard parity for the ＋ button). Bare ⌘T,
      // disjoint from ⌘⇧T (panel-select, requires Shift). addTerminal flips to the terminal
      // panel + makes the new one active; it's a no-op at the cap (openTerminal guards).
      // preventDefault pre-empts any OS "new tab" ⌘T.
      if (newTerminalChord(e)) {
        e.preventDefault();
        // Shared with the ＋ button (one impl). `addTerminal` is useCallback-stable, so
        // listing it in this listener's deps causes no re-registration churn.
        addTerminal();
        return;
      }
      // F-a WP4 (task 4.2) — ⌘↵ / ⇧⌘↵ send the staged prompt.
      //
      // ⚠️ SCOPED TO THE PROMPT PANEL BEING FRONT. These chords are inert everywhere else, which
      // is a safety property rather than tidiness (`prompt/promptSendRouting.ts` says why).
      //
      // ⚠️ Placed BEFORE the panel-select branch but it cannot shadow anything: Enter is not a
      // letter or a digit, so it is disjoint from every other chord in this router by key alone.
      //
      // ⚠️ The DECISION lives in `sendModeForChord` (pure, tested); this branch only executes
      // it. `null` means "not a send" and MUST fall through untouched — preventDefault-ing on a
      // non-match would make Enter dead across the app.
      const sendMode = sendModeForChord({
        frontPanel: panelRef.current,
        hasSendHandler: promptSendRef.current !== null,
        event: e,
      });
      if (sendMode !== null) {
        e.preventDefault();
        promptSendRef.current?.(sendMode);
        return;
      }
      // WP12 — ⌘1..⌘9 activates the Nth open-file tab (n past the end → last tab).
      // Bare ⌘+digit, disjoint from every ⌘⇧ chord and the bare-⌘P finder.
      // ⌘1..9 with no editor: consumed and inert, exactly what it does on an editor with no tabs.
      const tabN = tabSwitchIndex(e);
      if (tabN !== null) {
        e.preventDefault();
        if (s.editor) editorSplitRef.current?.activateIndex(tabN);
        return;
      }
      // M6 WP11 — SCOPED ⌘W: when a RIGHT-PANEL TERMINAL holds focus, ⌘W closes THAT
      // terminal instead of an editor tab. The term-pane's elements are focusable only
      // when the terminal panel is front (the editor/diff slots are display:none), so
      // "focus inside a term-pane" == "the terminal is the focused surface". Gated on
      // NOT-the-last-terminal (disallow-last → ⌘W is inert on the sole terminal). This
      // branch is BEFORE the editor close-tab branch so a focused terminal's ⌘W never
      // also closes an editor tab; when it routes, we swallow the event. Closing the
      // ACTIVE terminal is correct: only the active terminal is visible/focusable, so the
      // focused terminal IS terminals.activeId.
      if (
        s.terminal &&
        shouldCloseTerminalOnChord({
          isCloseChord: isCloseTabChord(e),
          terminalFocused:
            deriveRightSurface(document.activeElement) === "terminal",
          // Read the CURRENT list via the ref (the listener is registered on [visible],
          // so a captured `terminals` would be stale).
          canClose: !isLastTerminal(terminalsRef.current),
        })
      ) {
        e.preventDefault();
        e.stopPropagation();
        // Shared with the ✕ button (one impl). Close the ACTIVE terminal (the only
        // visible/focusable one, read via the ref above). `closeTerminalById` is
        // useCallback-stable. closeTerminal no-ops on the last.
        closeTerminalById(terminalsRef.current.activeId);
        return;
      }
      // WP13 — ⌘W closes the focused pane's active tab (via its dirty-guard; inert when
      // no tab is open — Sublime parity). Suppressed while the finder/search overlay is
      // open so ⌘W doesn't silently close a tab hidden behind it (cf. the wp6 overlay
      // shadowing MINOR). preventDefault pre-empts the OS "close window" ⌘W.
      // ⌘W with no editor: consumed and inert, as on an editor with no tabs (never let it fall
      // through to a window close).
      if (isCloseTabChord(e)) {
        if (overlayOpenRef.current) return;
        e.preventDefault();
        if (s.editor) editorSplitRef.current?.closeActiveTab();
        return;
      }
      // ⌘⇧E/⌘⇧D/⌘⇧T (+ ⌘⇧K Docs, M11 — GATED) panel-select. Deliberately NOT gated on
      // `finderOpen`/`searchOpen`: switching the panel underneath an open Cmd+P/⌘⇧F
      // overlay is an acceptable interleave (the overlay floats above; the panel behind
      // it just changes), so no !overlayOpen guard here — cf.
      // SURFACE-2026-06-20-QUALITY-WP6-PANEL-CHORD-UNDER-OVERLAY.
      //
      // The gate is passed to the PREDICATE, not checked after it: with the gate off
      // `panelForChord` returns null for ⌘⇧K, so we never reach `preventDefault` and the
      // keystroke passes through untouched. Matching-then-no-opping would still SWALLOW
      // the key, which the M10.9 seam contract forbids by name.
      const target = panelForChord(e, workflowFeaturesEnabledRef.current);
      if (target === null) return;
      if (
        (target === "editor" || target === "diff" || target === "terminal") &&
        !s[target]
      )
        return unavailable(target);
      e.preventDefault();
      showPanel(target);
    };
    document.addEventListener("keydown", onKeyDown, true); // capture phase
    return () => document.removeEventListener("keydown", onKeyDown, true);
    // All deps are identity-stable, so listing them never causes real re-registration
    // churn — included to satisfy exhaustive-deps honestly rather than suppress.
    // `workspaceId` keys the workspace (stable for a mounted host); `addTerminal` /
    // `closeTerminalById` are useCallback-memoized (the shared open/close impls). Everything
    // else read inside is a stable setter/ref.
  }, [visible, workspaceId, addTerminal, closeTerminalById, showPanel]);

  // WP11 Phase 5 — the FileTree rail. Lives INSIDE the editor slot (operator request
  // at review-quality 2026-06-21) so the Editor/Diff/Terminal tab row is the OUTER
  // full-width layer and the tree belongs to the editor panel, not the whole column.
  // The rail is the editor's nav affordance — it is only rendered in the editor slot,
  // so Diff + Terminal get full width structurally (superseding Phase 1's CSS-hide).
  // Kept MOUNTED with the always-mounted editor slot, so the expanded-dir Set + the
  // fs_tree walk survive an Editor→Diff→Editor round-trip.
  const fileTreeRail = (
    <div
      className={`file-tree-rail${treeCollapsed ? " is-collapsed" : ""}`}
      data-testid="file-tree-rail"
      // WP11 Part C — the dragged width overrides the CSS default. Not applied when
      // collapsed (the .is-collapsed rule pins width:auto for the strip).
      // M6 WP3 — apply the panel-fraction-capped width (effectiveRailWidth), not the
      // raw stored width, so the editor stays usable at the narrow 3:1 right panel.
      style={treeCollapsed ? undefined : { width: `${appliedRailWidth}px` }}
    >
      {/* QoL-WP5 — rail header: the collapse toggle + a "+ new file" action. The
          header is a flex row so the + sits at the trailing edge; the + is hidden
          when collapsed (the strip has no room + create needs the visible tree). */}
      <div className="file-tree-header" data-testid="file-tree-header">
        <button
          type="button"
          className="file-tree-collapse"
          data-testid="file-tree-collapse"
          aria-label={treeCollapsed ? "Show file tree" : "Hide file tree"}
          aria-expanded={!treeCollapsed}
          title={treeCollapsed ? "Show file tree" : "Hide file tree"}
          onClick={() => setTreeCollapsed((c) => !c)}
        >
          {treeCollapsed ? "›" : "‹ Files"}
        </button>
        {!treeCollapsed && (
          <button
            type="button"
            className="file-tree-newfile-btn"
            data-testid="file-tree-newfile-btn"
            aria-label="New file (⌘N)"
            title="New file (⌘N)"
            onClick={() => fileTreeRef.current?.beginNewFile()}
          >
            ＋
          </button>
        )}
        {/* QoL-WP5b P3 — header "new folder" (⊞), creates at the workspace root. */}
        {!treeCollapsed && (
          <button
            type="button"
            className="file-tree-newfile-btn"
            data-testid="file-tree-newfolder-btn"
            aria-label="New folder"
            title="New folder"
            onClick={() => fileTreeRef.current?.beginNewFolder()}
          >
            ⊞
          </button>
        )}
      </div>
      {/* The tree stays MOUNTED even when collapsed — CSS (.is-collapsed
          .file-tree-body { display:none }) hides the body in the strip. Keeping it
          mounted preserves the expanded-dir Set AND avoids re-issuing the fs_tree
          walk on every collapse→expand cycle. */}
      {fileOpError !== null && (
        <div
          className="file-tree-op-error"
          data-testid="file-tree-op-error"
          role="alert"
        >
          <span className="file-tree-op-error-text">{fileOpError}</span>
          <button
            type="button"
            className="file-tree-op-error-dismiss"
            data-testid="file-tree-op-error-dismiss"
            aria-label="Dismiss"
            title="Dismiss"
            onClick={() => setFileOpError(null)}
          >
            ×
          </button>
        </div>
      )}
      <FileTree
        ref={fileTreeRef}
        projectPath={projectPath}
        openPath={activePath}
        onOpen={openFile}
        onCreateFile={createFile}
        onCreateDir={createDir}
        onDeleteFile={requestDeleteFile}
        onDeleteFolder={requestDeleteFolder}
        gitStatusRefreshKey={gitStatusRefreshKey}
        fsTreeRefreshKey={fsTreeRefreshKey}
      />
      {/* WP11 Part C — drag handle on the rail's right edge. mousedown begins a
          document-tracked drag (onRailResizeStart); CSS hides it when the rail is
          collapsed so it can't be grabbed in that state. */}
      <div
        className="file-tree-resize"
        data-testid="file-tree-resize"
        role="separator"
        aria-orientation="vertical"
        aria-label="Resize file tree"
        onMouseDown={onRailResizeStart}
      />
    </div>
  );

  return (
    <div
      className="workspace-right"
      ref={rightHostRef}
      // M6 WP3 — the ED▶ collapse hides the right half (display:none). The panel +
      // all its state stay mounted (a layout hide, not a teardown), consistent with
      // the all-workspaces-stay-mounted invariant.
      style={collapsed ? { display: "none" } : undefined}
    >
      {/* WP11 Phase 5 — the right half is a single vertical column: the
          Editor/Diff/Terminal tab row on top (full width), then the panel slots. The
          FileTree rail is no longer a peer here — it lives INSIDE the editor slot
          below, so the tab row spans full width and the tree is editor-scoped. */}
      <div className="right-panel-main">
        {/* Clickable panel tabs — direct-select, coexisting with the ⌘⇧ chords. */}
        <div
          className="right-panel-toggle"
          role="tablist"
          aria-label="right panel"
        >
          {/* M11 WP2 — the DOCS tab. GATED: rendered only while the workflow-features
                gate is on, so with the gate off it does not EXIST in the DOM (not hidden,
                not disabled) — the M10.9 seam contract's requirement.

                ⚠️ FIRST in the row (operator decision, 2026-08-02 verify-human), and the
                default panel when the gate is on. For a workflow user, "where is this
                project?" is the question they open a workspace with — it precedes any
                editing question — so Docs leads and Editor follows. With the gate OFF this
                block does not render at all and Editor is first exactly as before. */}
          {workflowFeaturesEnabled && (
            <button
              type="button"
              role="tab"
              id={`paneltab-docs-${workspaceId}`}
              aria-selected={panel === "docs"}
              aria-controls={`panel-docs-${workspaceId}`}
              className={`panel-tab${panel === "docs" ? " is-active" : ""}`}
              data-testid="panel-tab-docs"
              onClick={() =>
                setPanel((cur) =>
                  selectPanel(cur, "docs", workflowFeaturesEnabled, surfaces),
                )
              }
              title="Docs (⌘⇧K)"
            >
              Docs
            </button>
          )}

          {/* F-a WP3 — the PROMPT tab. ⚠️ UNGATED, deliberately: unlike the Docs tab
                above there is no `workflowFeaturesEnabled &&` wrapper, because F-a is
                lite-IDE core that works on a bare install.

                ⚠️ SECOND, right after Docs (operator, 2026-09-22 verify-human) — it
                shipped between Diff and Terminal and was moved here. Docs ("where is
                this project?") and Prompt ("what am I asking for?") are both asked
                before any editing question, so the two orientation surfaces lead and
                the three editing surfaces follow. With the gate off the Docs block
                above does not render and Prompt is simply first. ⚠️ This JSX order and
                `AVAILABLE_PANELS` must agree — the array is what the guards iterate,
                this is what the user sees; they are two places and neither implies the
                other. */}
          <button
            type="button"
            role="tab"
            id={`paneltab-prompt-${workspaceId}`}
            aria-selected={panel === "prompt"}
            aria-controls={`panel-prompt-${workspaceId}`}
            className={`panel-tab${panel === "prompt" ? " is-active" : ""}${
              hasDraft ? " has-draft" : ""
            }`}
            data-testid="panel-tab-prompt"
            // P3.4 — an ATTRIBUTE, not only a class, so the state is assertable without
            // depending on a styling detail. Reflects STORED draft presence, so it is
            // correct for a Prompt panel the operator is not currently looking at.
            data-has-draft={hasDraft ? "true" : "false"}
            onClick={() =>
              setPanel((cur) =>
                selectPanel(
                  cur,
                  "prompt",
                  workflowFeaturesEnabledRef.current,
                  surfacesRef.current,
                ),
              )
            }
            title="Prompt (⌘⇧O)"
          >
            Prompt
          </button>

          {surfaces.editor && (
            <button
              type="button"
              role="tab"
              id={`paneltab-editor-${workspaceId}`}
              aria-selected={panel === "editor"}
              aria-controls={`panel-editor-${workspaceId}`}
              className={`panel-tab${panel === "editor" ? " is-active" : ""}`}
              data-testid="panel-tab-editor"
              onClick={() =>
                setPanel((cur) =>
                  selectPanel(
                    cur,
                    "editor",
                    workflowFeaturesEnabledRef.current,
                    surfacesRef.current,
                  ),
                )
              }
              title="Editor (⌘⇧E)"
            >
              Editor
            </button>
          )}
          {surfaces.diff && (
            <button
              type="button"
              role="tab"
              id={`paneltab-diff-${workspaceId}`}
              aria-selected={panel === "diff"}
              aria-controls={`panel-diff-${workspaceId}`}
              className={`panel-tab${panel === "diff" ? " is-active" : ""}`}
              data-testid="panel-tab-diff"
              onClick={() =>
                setPanel((cur) =>
                  selectPanel(
                    cur,
                    "diff",
                    workflowFeaturesEnabledRef.current,
                    surfacesRef.current,
                  ),
                )
              }
              title="Diff (⌘⇧D)"
            >
              Diff
            </button>
          )}
          {surfaces.terminal && (
            <button
              type="button"
              role="tab"
              id={`paneltab-terminal-${workspaceId}`}
              aria-selected={panel === "terminal"}
              aria-controls={`panel-terminal-${workspaceId}`}
              className={`panel-tab${panel === "terminal" ? " is-active" : ""}`}
              data-testid="panel-tab-terminal"
              onClick={() =>
                setPanel((cur) =>
                  selectPanel(
                    cur,
                    "terminal",
                    workflowFeaturesEnabledRef.current,
                    surfacesRef.current,
                  ),
                )
              }
              title="Terminal (⌘⇧T)"
            >
              Terminal
            </button>
          )}

          {/* WP8 — external-app launchers, right-aligned past a divider so they
                read as ACTIONS distinct from the selectable Editor/Diff tabs.
                Both KEPT permanently (the Sublime Text pop is no longer removed);
                only the old ⌘⇧O Text hotkey was dropped — these buttons are the
                sole affordance. Each calls its backend command with this host's
                projectPath (always the focused tab — a backgrounded host is
                display:none and unclickable). */}
          <span className="panel-launch-group" aria-hidden="true" />
          {surfaces.sublimeText && (
            <button
              type="button"
              className="panel-launch"
              data-testid="sublime-open"
              onClick={() => void openSublime(projectPath)}
              aria-label="Open in Sublime Text"
              title="Open in Sublime Text"
            >
              <SublimeTextIcon />
            </button>
          )}
          {surfaces.sublimeMerge && (
            <button
              type="button"
              className="panel-launch"
              data-testid="smerge-open"
              onClick={() => void openSublimeMerge(projectPath)}
              aria-label="Open in Sublime Merge"
              title="Open in Sublime Merge"
            >
              <SublimeMergeIcon />
            </button>
          )}
          {surfaces.finderReveal && (
            <button
              type="button"
              className="panel-launch"
              data-testid="finder-open"
              onClick={() => void openFinder(projectPath)}
              aria-label="Reveal in Finder"
              title="Reveal in Finder"
            >
              <FinderIcon />
            </button>
          )}
          {/* M16 WP2 (R-4b) — open the ACTIVE editor file tab in its default macOS app. Works
                for any file, not just media; the media info card points here. Disabled (not
                hidden, so the cluster does not shift) when the Editor surface is not showing
                or its focused pane has no file tab. */}
          {surfaces.defaultApp && (
            <button
              type="button"
              className="panel-launch"
              data-testid="open-default-app"
              disabled={defaultAppTarget === null}
              onClick={() => {
                if (defaultAppTarget !== null)
                  void openInDefaultApp(projectPath, defaultAppTarget);
              }}
              aria-label="Open in default app"
              title={
                defaultAppTarget !== null
                  ? "Open in default app"
                  : "Open in default app (open a file in the editor first)"
              }
            >
              <OpenExternalIcon />
            </button>
          )}
          {/* M5 WP5 (rework) — the tri-state PiP MODE control. Cycles Off→On→Auto→Off; the
                label shows the current mode so the state is legible (the dead-end fix: the
                regime is explicit, not inferred). Off = hidden; On = shown + pinned; Auto =
                summon-when-away. The View-menu radio is the other affordance. Display-only:
                the PiP mirrors status, it never controls workspaces. */}
          <button
            type="button"
            className="panel-launch"
            data-testid="pip-toggle"
            data-pip-mode={pipMode}
            onClick={() => {
              const next =
                pipMode === "off" ? "on" : pipMode === "on" ? "auto" : "off";
              // Optimistic; the `pip-mode` broadcast confirms. Publishing through the seam
              // updates EVERY workspace at once — the old per-instance state updated only this one.
              setPipModeOptimistic(next);
              void invoke("pip_set_mode", { mode: next }).catch((e) => {
                console.error("[claudesk] pip_set_mode failed:", e);
              });
            }}
            aria-label={`Picture-in-Picture: ${pipMode} (click to change)`}
            title={`PiP: ${pipMode === "off" ? "Off" : pipMode === "on" ? "On (pinned)" : "Auto (summon when away)"} — click to cycle`}
          >
            <PipIcon />
            <span className="pip-mode-tag" aria-hidden="true">
              {pipMode === "off" ? "○" : pipMode === "on" ? "●" : "◐"}
            </span>
          </button>
        </div>

        {/* Editor split (WP12) — kept mounted; hidden (not unmounted) when Diff is
              front so every pane's tabs + buffers + scroll survive the switch.
              EditorSplit owns the pane model; each pane has its own tab strip +
              open-file set (PaneTabs). Files open via the Cmd+P finder (WP6), the
              WP10 file tree, the diff "Open", or (WP7) a search result — all through
              `openFile` → the focused pane. */}
        {/* WP11 Phase 5 — the editor slot is a horizontal flex: the FileTree rail
              (left) + the EditorSplit. The rail lives HERE (not as a panel-column
              peer) so it is structurally editor-only — Diff + Terminal slots below
              have no rail and get full width. */}
        {surfaces.editor && (
          <div
            className="right-panel-slot right-panel-slot--editor"
            id={`panel-editor-${workspaceId}`}
            role="tabpanel"
            aria-labelledby={`paneltab-editor-${workspaceId}`}
            style={{ display: panel === "editor" ? "flex" : "none" }}
          >
            {fileTreeRail}
            <EditorSplit
              ref={editorSplitRef}
              projectPath={projectPath}
              active={visible && panel === "editor"}
              highlightTarget={highlightTarget}
              onActivePathChange={setActivePath}
              // WP11 — a save changes the file's git status; bump the key so the
              // FileTree re-fetches its status map and refreshes the row indicators.
              onSaved={() => setGitStatusRefreshKey((k) => k + 1)}
            />
          </div>
        )}

        {/* Diff panel — kept mounted; the selected-file diff survives the switch.
              `active` is gated on BOTH workspace visibility AND the diff panel being
              front so a backgrounded panel doesn't auto-refresh its file list. */}
        {surfaces.diff && (
          <div
            className="right-panel-slot"
            id={`panel-diff-${workspaceId}`}
            role="tabpanel"
            aria-labelledby={`paneltab-diff-${workspaceId}`}
            style={{ display: panel === "diff" ? "flex" : "none" }}
          >
            <Suspense
              fallback={
                <div className="diff-loading" data-testid="diff-loading" />
              }
            >
              <DiffPanel
                projectPath={projectPath}
                active={visible && panel === "diff"}
                // "Open" always opens the live working-tree file (by design — see
                // DiffPanel onOpenInEditor doc). Same seam as the finder + tree.
                onOpenInEditor={openFile}
              />
            </Suspense>
          </div>
        )}

        {/* F-a WP3 — the PROMPT panel: a Claudesk-owned prose buffer for composing a
              prompt before it reaches CC. UNCONDITIONALLY MOUNTED and display-toggled
              like its Editor/Diff/Terminal siblings — NOT the Docs slot's conditional
              mount, which is conditional only because Docs is gated. `selectPanel` can
              return "prompt" for every user, so this slot must never be absent (the
              SURFACE-2026-06-20-QUALITY-WP5-TERMINAL-SEAM-UNTESTED blank-slot guard).

              Phase 1 ships the seam with placeholder content; the CM6 prose view lands
              in Phase 2 and the draft wiring in Phase 3. */}
        <div
          className="right-panel-slot right-panel-slot--prompt"
          id={`panel-prompt-${workspaceId}`}
          role="tabpanel"
          aria-labelledby={`paneltab-prompt-${workspaceId}`}
          style={{ display: panel === "prompt" ? "flex" : "none" }}
        >
          <Suspense fallback={<div className="prompt-loading" />}>
            <PromptPanel
              projectPath={projectPath}
              visible={visible}
              panelFront={panel === "prompt"}
              onDraftPresenceChange={setHasDraft}
              ccSessionId={ccSessionId}
              onRegisterSend={registerPromptSend}
              onRegisterCompanion={registerPromptCompanion}
              onSendFailure={onInjectFailure}
              focusRequest={promptFocusRequest}
              quietFrontRef={quietFrontRef}
            />
          </Suspense>
        </div>

        {/* WP9/M6-WP11 — the TERMINAL panel: now a LIST of login shells. A sub-tab row
              (●1 │ ●2 │ ＋) on top; one terminal visible at a time, the rest kept MOUNTED
              (display:none) so every shell session + scrollback survives switching
              terminals, panels, and center-stage. Closing a tab unmounts its pane →
              XtermPane reaps the PTY. The slot is always mounted (the SURFACE-2026-06-20
              guard: selectPanel can return "terminal", so the slot must never be blank). */}
        {surfaces.terminal && (
          <div
            className="right-panel-slot right-panel-slot--terminal"
            id={`panel-terminal-${workspaceId}`}
            role="tabpanel"
            aria-labelledby={`paneltab-terminal-${workspaceId}`}
            style={{ display: panel === "terminal" ? "flex" : "none" }}
          >
            {/* Sub-tab row — always shown (plan decision 3): even one terminal gets a
                  one-tab row so the ＋ has a stable home. Mirrors the panel-tab idiom. */}
            <div
              className="term-tab-row"
              role="tablist"
              aria-label="terminals"
              data-testid="term-tab-row"
            >
              {terminals.entries.map((t, i) => (
                <div
                  key={t.id}
                  role="tab"
                  id={`termtab-${t.id}`}
                  aria-selected={t.id === terminals.activeId}
                  aria-controls={`termpane-${t.id}`}
                  className={`term-tab${t.id === terminals.activeId ? " is-active" : ""}`}
                  data-testid={`term-tab-${t.id}`}
                  onClick={() => switchTerminalTo(t.id)}
                  title={`Terminal ${i + 1}`}
                >
                  <span className="term-tab-label">{`●${i + 1}`}</span>
                  {/* No ✕ on the sole tab — closing the last terminal is disallowed
                        (the panel always keeps ≥1 shell). */}
                  {!isLastTerminal(terminals) && (
                    <button
                      type="button"
                      className="term-tab-close"
                      data-testid={`term-tab-close-${t.id}`}
                      aria-label={`Close terminal ${i + 1}`}
                      title={`Close terminal ${i + 1}`}
                      onClick={(e) => {
                        e.stopPropagation(); // don't also switch to the tab we're closing
                        closeTerminalById(t.id);
                      }}
                    >
                      ✕
                    </button>
                  )}
                </div>
              ))}
              <button
                type="button"
                className="term-tab-add"
                data-testid="term-tab-add"
                aria-label="New terminal (⌘T)"
                title={
                  canOpenTerminal(terminals)
                    ? "New terminal (⌘T)"
                    : `Maximum ${MAX_TERMINALS} terminals`
                }
                disabled={!canOpenTerminal(terminals)}
                onClick={addTerminal}
              >
                ＋
              </button>
            </div>
            {/* The terminal panes — one per entry, all MOUNTED, only the active one shown.
                  M6 WP11 Phase 3 — the forwarded terminalPaneRef binds to the ACTIVE
                  terminal's pane (the others get `undefined`). This IS the zoom-follows-
                  focused mechanism: only the active terminal is visible + focusable (the
                  rest are display:none), so the focused terminal is ALWAYS the active one,
                  and the WP10 zoom router (Workspace.applyTerminalZoom → termPaneRef.current)
                  therefore always zooms the focused terminal. Switching the active tab
                  re-binds this object ref to the new active pane during commit, so a later
                  zoom chord lands on it. (A separate per-terminal handle registry — the
                  Phase-3 plan's decision 5 — would be redundant: the active-ref already
                  resolves "which of N is focused" for free. Simpler, less bug surface.) */}
            <div className="term-panes">
              {terminals.entries.map((t) => (
                <div
                  key={t.id}
                  className="term-pane-slot"
                  id={`termpane-${t.id}`}
                  role="tabpanel"
                  aria-labelledby={`termtab-${t.id}`}
                  style={{
                    display: t.id === terminals.activeId ? "flex" : "none",
                  }}
                >
                  <TerminalPane
                    ref={
                      t.id === terminals.activeId ? terminalPaneRef : undefined
                    }
                    sessionId={t.id}
                    projectPath={projectPath}
                    onCopyFailed={onCopyFailed}
                    active={
                      visible &&
                      panel === "terminal" &&
                      t.id === terminals.activeId
                    }
                  />
                </div>
              ))}
            </div>
          </div>
        )}

        {/* M11 WP2 — the DOCS slot. GATED: the whole slot is absent while the gate is
              off, so there is no empty tabpanel and no mounted component behind it.
              Unlike its siblings this slot is NOT unconditionally mounted — the
              SURFACE-2026-06-20 "never blank" guard is satisfied differently here:
              `selectPanel` cannot return "docs" while the gate is off (and
              `reconcilePanel` evicts it if the gate flips), so the panel can never be
              front without this slot existing. */}
        {workflowFeaturesEnabled && (
          <div
            className="right-panel-slot right-panel-slot--docs"
            id={`panel-docs-${workspaceId}`}
            role="tabpanel"
            aria-labelledby={`paneltab-docs-${workspaceId}`}
            style={{ display: panel === "docs" ? "flex" : "none" }}
          >
            {/* M17 WP7 — Docs reads the project on either kind: `docs_list` / `docs_read` route by
                target in the backend (`remote_fs` for a remote workspace), so the panel is the same. */}
            <Suspense fallback={null}>
              <DocsPanel
                projectPath={projectPath}
                visible={visible}
                workspaceId={workspaceId}
                panelFront={panel === "docs"}
                onNotice={onDocsNotice}
              />
            </Suspense>
          </div>
        )}
      </div>

      {/* WP6 — Cmd+P fuzzy file finder overlay. Only the focused workspace mounts
          it (gated on `visible` via the chord listener + this render guard).
          Selecting a file opens it into the editor (active-pane via openFile). */}
      {visible && surfaces.finder && finderOpen && (
        <FileFinder
          projectPath={projectPath}
          onOpen={openFile}
          onClose={() => setFinderOpen(false)}
        />
      )}

      {/* WP7 — project-wide search ("Find in Files") QUERY overlay. Like the finder,
          only the focused workspace mounts it. The query is LIFTED here so re-opening
          ⌘⇧F restores it; the RESULTS render into the persistent "Find Results" editor
          tab (handleSearchResults), NOT this overlay — so the operator clicks through
          matches in the tab and the overlay stays a thin query box. */}
      {visible && surfaces.projectSearch && searchOpen && (
        <Suspense fallback={null}>
          <ProjectSearch
            projectPath={projectPath}
            query={searchQuery}
            onQueryChange={(q) => {
              setSearchQuery(q);
              // Editing the query invalidates the last search's counts — Replace All
              // re-gates until a fresh search runs (so we never replace against a query
              // the displayed count no longer matches).
              setLastCounts(null);
            }}
            replacement={replacement}
            onReplacementChange={setReplacement}
            error={searchError}
            onError={setSearchError}
            onResults={handleSearchResults}
            canReplace={lastCounts !== null && lastCounts.matches > 0}
            onReplaceAll={onReplaceAll}
            onClose={() => setSearchOpen(false)}
          />
        </Suspense>
      )}

      {/* WP7 Phase 3 — Replace-All confirm (blast-radius counts). Reuses the shared
          ConfirmModal; only mounts while the query overlay is open + a search has run. */}
      {visible &&
        surfaces.projectSearch &&
        searchOpen &&
        replaceConfirmOpen &&
        lastCounts && (
          <ConfirmModal
            spec={replaceAllSpec(
              lastCounts.matches,
              lastCounts.files,
              replacement,
            )}
            onChoose={onReplaceConfirm}
          />
        )}

      {/* QoL-WP5 — delete-file confirm (danger). Only the focused workspace mounts it;
          resolving (delete/cancel) clears pendingDelete. The basename is shown so the
          operator knows exactly which file. */}
      {visible && surfaces.fileTree && pendingDelete && (
        <ConfirmModal
          spec={deleteFileSpec(labelForPath(pendingDelete))}
          onChoose={onDeleteConfirm}
        />
      )}

      {/* QoL-WP5b — delete-FOLDER confirm (danger, stronger than single-file). Shows the
          folder basename + descendant count + "moved to Trash (recoverable)". Only the
          focused workspace mounts it; resolving (delete/cancel) clears pendingDeleteFolder. */}
      {visible && surfaces.fileTree && pendingDeleteFolder && (
        <ConfirmModal
          spec={deleteFolderSpec(
            labelForPath(pendingDeleteFolder.path),
            pendingDeleteFolder.count,
          )}
          onChoose={onDeleteFolderConfirm}
        />
      )}
    </div>
  );
}
