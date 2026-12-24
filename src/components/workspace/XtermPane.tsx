// WP7 — XtermPane: the left half of a workspace, now backed by a real CC PTY.
//
// Replaces the WP5 mock banner with a live `claude --dangerously-skip-permissions`
// session: on mount it calls `cc_spawn`, streams `cc-output-<sid>` into the
// terminal, pipes xterm `onData` keystrokes to `cc_input`, and propagates fit
// resizes to `cc_resize`. The session lifecycle (spawning / live / ended / error)
// is the pure `bridge` state machine; this component only wires it to React + IPC.
//
// DOM renderer ONLY — @xterm/addon-webgl is deliberately never imported (research:
// ~16 WebGL contexts/page cap; the tab shell would hit it).
//
// Error surfacing: a `cc_spawn` rejection is a silent dead-click unless surfaced
// (the WP6 picker MAJOR lesson — Tauri `invoke` rejections vanish without a catch).
// Here the bridge `error` phase renders the message with a Retry button.

import { planTerminalScroll } from "../../companion/terminalScroll";
import {
  forwardRef,
  useCallback,
  useEffect,
  useImperativeHandle,
  useReducer,
  useRef,
  useState,
} from "react";
import { Terminal } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import { SerializeAddon } from "@xterm/addon-serialize";
import { invoke } from "@tauri-apps/api/core";
import {
  FIRE_DELAY_MS,
  fireAutoResume,
  shouldScheduleFire,
} from "./autoResumeFire";
import type { AutoResumeAction, OpenIntent } from "../../state/predictAction";
import {
  takeSpawnArgs,
  type SpawnIntentRef,
  spawnCommandFor,
} from "../../cc/spawnArgs";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import "@xterm/xterm/css/xterm.css";
import {
  bridgeReducer,
  decodeBase64,
  encodeBase64,
  initialBridgeState,
} from "../../cc/bridge";
import { spawnTriggerDeps } from "../../cc/spawnTrigger";
import { shouldSpawnOnActive } from "../../cc/respawnGuard";
import {
  registerTerminalSerializer,
  unregisterTerminalSerializer,
} from "./terminalMirror";
import { routeCcInput } from "./ccInputRouting";
import { trimTrailingBlankRows } from "./mirrorTrim";
import { loadTerminalFontSize } from "./terminalFontZoom";
import { registerOsc52 } from "./osc52";
import { useTauriListen } from "../../useTauriListen";
import {
  WORKSPACE_STATUS_EVENT,
  type WorkspaceStatusUpdate,
} from "../../state/workspaceStatus";
import {
  clampPosition,
  compact,
  navState,
  positionAtNewest,
  pruneTags,
  scrollTargetFor,
  selectedTag,
  shouldRecordTurnStart,
  stepTurn,
  type StepDirection,
  type TurnMarker,
  type TurnNavState,
  type TurnPosition,
} from "./turnMarkers";
import type { SupervisorOrigin } from "../../state/supervisor/turnOrigin";

/**
 * The nav state plus WHO STARTED the selected turn: `null` for the operator (or unknown), or the
 * supervisor's origin when it fired that turn. The readout renders `⚙` from `origin`.
 */
export interface TurnNavView extends TurnNavState {
  readonly origin: SupervisorOrigin | null;
  /**
   * The pane is showing xterm's ALTERNATE screen (Claude Code's fullscreen view): it keeps no
   * scrollback, so there is nothing to jump through and both ends are closed.
   */
  readonly fullscreen: boolean;
}

/**
 * Imperative handle exposed via `ref` (QoL-WP3). The parent `Workspace` calls
 * `focus()` on the false→true `visible` edge so promoting a workspace to center stage
 * lands keyboard focus in its left CC terminal with zero clicks. Focus-only — it calls
 * `term.focus()` and NEVER writes a byte to the PTY (no cc_input, no \r/\n, no forced
 * resize), so a switch can't inject a spurious prompt line (the WP4 bug class).
 */
/** What `XtermPaneHandle.scroll` did, or what the caller must write. */
export type TerminalScrollResult =
  | { kind: "moved" }
  | { kind: "still" }
  | { kind: "wheel"; bytes: string }
  | { kind: "refuse" }
  | { kind: "absent" };

export interface XtermPaneHandle {
  focus(): void;
  /**
   * M21 WP4 — the companion link's `scroll` by `lines` (negative = up): what the WHEEL does here,
   * decided by `planTerminalScroll` from this terminal's own state. On the normal buffer it moves
   * xterm's viewport (`scrollLines`; the buffer moves even in a `display:none` workspace) and says
   * whether it moved; on an alternate-screen TUI with mouse tracking (Claude Code) it RETURNS the
   * wheel bytes for the caller to write through the injection funnel (this pane never writes).
   */
  scroll(lines: number): TerminalScrollResult;
  /**
   * M6 WP3 — re-fit the terminal to its container and push cols/rows to the PTY.
   * Called by the parent on the un-collapse edge (display:none → shown): the
   * ResizeObserver may not reliably fire on a display flip under WKWebView, so the
   * parent nudges a fit. No-op while the host is still hidden (offsetParent guard).
   */
  refit(): void;
  /**
   * M6 WP4 — set the xterm font size live (focus-scoped ⌘+/⌘−/⌘0 zoom). Applies
   * `term.options.fontSize = px` then re-fits: a font change alters the cell size,
   * so the column/row count must be recomputed and pushed to the PTY (fitAndResize
   * does both). No-op before the terminal mounts. The PERSISTENCE + the next-size
   * math live in the parent (Workspace) via terminalFontZoom.ts; this handle is the
   * thin apply seam, so XtermPane stays unaware of the routing/storage.
   */
  setFontSize(px: number): void;
  /**
   * M13 WP3 P2.1 — kill the current CC session and re-spawn a fresh one in this pane.
   *
   * ⚠️ This EXPOSES the existing `handleRelaunch` (the Relaunch button's own path); it does
   * NOT add a second respawn route. That matters because the sequence is subtle and already
   * correct: kill → null the session ref → clear the spawn-once latch → `dispatch({relaunch})`,
   * which lets the SINGLE deferred-spawn trigger fire the nonce bump, so relaunch and
   * first-spawn share one nonce-bump path and cannot double-spawn.
   *
   * ⚠️ It deliberately does NOT clear `hasFiredRef` (auto-resume's consume-once latch). A
   * relaunch re-spawns but must NOT re-type `/session-restore` against a `.session.md` the
   * first fire already deleted — the M12 defect. A programmatic caller that wants a restore
   * after relaunching must inject it itself.
   */
  relaunch(): void;
  /**
   * M13.5 WP3 — step the viewport one CC turn earlier (`"prev"`) or later (`"next"`).
   *
   * ⚠️ **POSITION-based, not viewport-based (AC-1).** The selected turn advances by exactly one
   * in list order on every call, whether or not that turn's start happens to be on screen
   * already. Returns `true` when a turn was selected at all — i.e. there was something to
   * navigate — and `false` only when nothing is reachable.
   *
   * ⚠️ **`true` does NOT promise the viewport pixel-moved, and must not be read that way.**
   * Near the buffer end the scroll clamps to `maxScroll` (the last `rows` lines are always on
   * screen together), so the position advances while the viewport stays put. Conflating those
   * two is the exact defect this WP fixes: the old `jumpToPreviousTurn` returned "moved" for a
   * clamped scroll, the caller believed it, and the walk advanced past a turn it never showed.
   * The honest signal for the UI is {@link turnNavState}, not this boolean.
   *
   * ⚠️ The DECISION is `turnMarkers.stepTurn` + `scrollTargetFor` — pure functions asserted as
   * values. This method only reads the geometry and applies the result. `arch.md`: scroll
   * geometry must never be read off an element (jsdom reports `clientHeight === 0` for visible
   * ones; WebKit's own `scrollTop` retention has vacated live proofs here before), so the
   * target is computed, not measured.
   */
  stepTurn(direction: StepDirection): boolean;
  /**
   * M13.5 WP3 — the nav state for the CURRENT position: which ends are open (AC-4) and where
   * we are (AC-5). One call, one source, so a disabled button and its readout cannot disagree.
   */
  turnNavState(): TurnNavView;
}

interface XtermPaneProps {
  workspaceId: string;
  /** Absolute path the session is `cd`'d into. */
  projectPath: string;
  /** Called once the backend issues a session id, so WorkspaceList can store it. */
  onSessionId?: (sessionId: string) => void;
  /**
   * The Tauri spawn command to call. Defaults to `cc_spawn` (the left-half Claude Code
   * pane); the WP9 second-terminal panel passes `term_spawn` (login shell). Both return
   * a session id and stream on `cc-output-<sid>`/`cc-exit-<sid>` — the input/resize/kill
   * commands + events are session-id-keyed and command-agnostic, so only the spawn call
   * + the overlay copy differ.
   */
  spawnCommand?: "cc_spawn" | "term_spawn";
  /** Overlay copy shown when the spawn fails (defaults to the Claude Code wording). */
  errorTitle?: string;
  /** data-testid on the pane host (defaults to `xterm-pane`). */
  testId?: string;
  /**
   * M14 WP0 — every chunk of input this pane forwards INTO the pty, raw.
   *
   * ⚠️ **THIS IS THE UNSENT-INPUT WATERMARK'S ONLY FEED, AND THE HANDLER BELOW IS THE ONLY
   * CALLER.** The supervisor uses it to avoid firing a slash command over a half-typed line.
   * ⚠️ **Called with the chunk BEFORE base64 encoding** — the watermark is byte-level and
   * `encodeBase64` is the transport, not a decision point.
   *
   * ⚠️ **DO NOT call this from anywhere that is not genuine operator input.** `injectCommand`
   * deliberately does not route through xterm, which is what keeps the machine's own writes
   * from suppressing the machine (AC-7). A second caller here would silently break that.
   */
  onInputForwarded?: (chunk: string) => void;
  /**
   * M6 WP11 — rendered as `data-session-id` on the pane host so the focus-scoped zoom
   * router (Workspace) can resolve WHICH terminal among N holds focus
   * (`activeElement.closest('[data-testid="term-pane"]').dataset.sessionId`). Optional;
   * the single CC pane omits it (its zoom routes by the left/right half, not by id).
   */
  dataSessionId?: string;
  /**
   * Whether the pane is currently visible/front. Defaults to `true` (the always-visible
   * left-half CC pane). The WP9 terminal panel (display:none until its tab is front)
   * passes `visible && panel === "terminal"`: the spawn is DEFERRED until first active
   * (no shell into a zero-size hidden xterm; no shell for an unopened panel), and a
   * refit+repaint fires on each transition to active so a hidden-then-revealed terminal
   * redraws (SIGWINCH → the shell repaints its prompt).
   */
  active?: boolean;
  /**
   * M12 WP3 Phase 4 — the auto-resume action this workspace open resolved to, or `null`.
   *
   * ⚠️ **Only the INJECT arm is honored here.** The `--continue` arm is spawn ARGV, resolved
   * entirely in Rust (`Registry::spawn` consumes the unclean flag and passes `--continue` to
   * `build_agent_argv`), so it never reaches the frontend's fire path — it needs no injection
   * and no delay. Passing an argv action here is harmless and injects nothing; `shouldInject`
   * branches on the action's `kind`.
   *
   * Defaults to `null` so the WP9 terminal panel and every other `XtermPane` consumer is
   * unaffected — a pane with no action behaves exactly as before.
   */
  pendingAction?: AutoResumeAction;
  /**
   * M12 WP3 P4.6 — which picker door opened this workspace, forwarded to `cc_spawn` so the
   * backend can gate the auto-resume **argv** arm (`--continue`).
   *
   * ⚠️ **This is a SEPARATE prop from `pendingAction` and must stay so.** `pendingAction`
   * governs only the *inject* arm, and `null` is ambiguous — it means both "the no-fire door was
   * used" and "the row door was used but there was no signal". The argv arm needs those
   * distinguished (suppress vs. nothing-to-suppress), and conflating them shipped a defect where
   * the `⏵` door resumed a conversation the user had explicitly declined.
   *
   * Only forwarded for `cc_spawn`; `term_spawn` (the WP9 shell) has no resume arm.
   */
  openIntent?: OpenIntent;
  /**
   * A one-shot intent for the NEXT `cc_spawn`, overriding `openIntent` once. A drive-mode apply
   * sets it to `turn-respawn` immediately before `relaunch()`; the spawn reads and clears it. See
   * `cc/spawnArgs.ts`.
   */
  spawnIntentRef?: SpawnIntentRef;
  /**
   * M13.5 WP3 P3.3 — record a turn-start marker each time this pane's CC session begins a
   * turn, so the jump affordance can scroll back to it.
   *
   * ⚠️ **Defaults to `false`, and that default is load-bearing.** `XtermPane` is SHARED: the
   * WP9 right-panel terminal mounts it with `spawnCommand="term_spawn"` for a login shell
   * (`TerminalPane.tsx`), and a shell has no notion of a "turn". Marking unconditionally
   * would give every second-terminal panel a meaningless affordance and a marker per stray
   * hook event. Only the left-half CC pane opts in.
   */
  markTurnStarts?: boolean;
  /**
   * M13.5 WP3 — fired each time a turn-start marker is recorded for this pane, and each time the
   * pane enters or leaves the alternate screen (R4, paydown-2026-12-24 WP6).
   *
   * ⚠️ **This edge exists because its absence was a shipped defect** (found by the operator at
   * Phase 3 verify-human). The marker list lives in a ref here, so the parent's affordance has
   * no way to learn that a *new* turn made a previously-empty list non-empty. Without this
   * callback, `Workspace`'s `jumpInert` flag — set when a click finds nothing — could only ever
   * be cleared by a later *successful* click, so after one dead click on a fresh session the
   * button stayed dimmed and kept asserting "no earlier turn start is still in the scrollback"
   * even while markers existed. A UI that lies is worse than the dead click it replaced.
   *
   * Same defect SHAPE as the M13.5 WP2 CRITICAL: a mechanism correct in itself sitting behind a
   * caller that never learns about it (`arch.md` — hit four times in this repo). The fix is the
   * missing edge, not a re-read.
   */
  onTurnNavChange?: (nav: TurnNavView) => void;
  /**
   * Turn attribution — called once per recorded turn start to ask whether the supervisor started
   * it. Returns its origin (consumed: see `turnOrigin.claimOrigin`) or `null`.
   *
   * ⚠️ Only the CC pane passes it, for the same reason only it passes `markTurnStarts`. The pane
   * stays unaware of the supervisor beyond the origin's type: the parent owns the claim.
   */
  claimTurnOrigin?: () => SupervisorOrigin | null;
  /**
   * M17 WP5 — the auto-resume fire's notice when a REMOTE folder's trust withheld the command
   * (`fireAutoResume` → `onWithheld`). The workspace shows it in its toast.
   */
  onAutoResumeWithheld?: (notice: string) => void;
  /**
   * paydown-2026-11-27 WP8 — an OSC 52 copy that did NOT reach the clipboard (over the cap, or the
   * write failed), in plain words. The workspace shows it as an error notice: a silent failure
   * would paste the previous clipboard as if it were this copy.
   */
  onCopyFailed?: (notice: string) => void;
}

/** Whether `term` shows the alternate screen now. Read at call time, never cached. */
function isFullscreen(term: Terminal | null): boolean {
  return term?.buffer.active.type === "alternate";
}

export const XtermPane = forwardRef<XtermPaneHandle, XtermPaneProps>(
  function XtermPane(
    {
      workspaceId,
      projectPath,
      onSessionId,
      spawnCommand = "cc_spawn",
      errorTitle = "Could not start Claude Code",
      testId = "xterm-pane",
      dataSessionId,
      active = true,
      pendingAction = null,
      openIntent = "fire",
      spawnIntentRef,
      markTurnStarts = false,
      onTurnNavChange,
      onInputForwarded,
      claimTurnOrigin,
      onAutoResumeWithheld,
      onCopyFailed,
    },
    ref,
  ) {
    const hostRef = useRef<HTMLDivElement | null>(null);
    const termRef = useRef<Terminal | null>(null);
    const fitRef = useRef<FitAddon | null>(null);
    // M13.5 WP3 — the recorded turn-start markers, oldest→newest, and which one is currently
    // selected. REFS, not state: nothing in the render output depends on them (the controls ask
    // via the imperative handle), so re-rendering on every turn start would be pure cost. The
    // pure model in `turnMarkers.ts` owns all the logic.
    const turnMarkersRef = useRef<TurnMarker[]>([]);
    const turnPositionRef = useRef<TurnPosition>(positionAtNewest);
    // Turn attribution — the supervisor's origin per marker id, for the turns it started. A side
    // table rather than a field on the marker: markers are xterm's `IMarker` objects, and this
    // keeps the pure model in `turnMarkers.ts` free of the supervisor. Pruned with the markers.
    const turnOriginsRef = useRef<Map<number, SupervisorOrigin>>(new Map());
    // The nav state for the current position, with the selected turn's origin. ONE builder, so
    // the push (`onTurnNavChange`) and the pull (`turnNavState()`) cannot disagree.
    const turnNavView = useCallback((): TurnNavView => {
      const markers = turnMarkersRef.current;
      const position = turnPositionRef.current;
      if (isFullscreen(termRef.current)) {
        return { ...navState([]), origin: null, fullscreen: true };
      }
      return {
        ...navState(markers, position),
        origin: selectedTag(markers, position, turnOriginsRef.current),
        fullscreen: false,
      };
    }, []);
    // ⚠️ THE ONE WRITER of `turnPositionRef` — every position change goes through here.
    //
    // `arch.md` records this repo's recurring defect shape, hit four times and once as a shipped
    // CRITICAL: *"extracting a pure state machine proves the MACHINE, not its CALLER"*, with the
    // corollary that shared-state writes must be funnelled through ONE function and the guard
    // placed on THAT function. Two writers here is how the eviction re-clamp (AC-7) and the
    // new-turn reset (AC-6) drift apart: one path re-clamps, the other does not, and the stale
    // index survives until it targets a disposed marker.
    //
    // ⚠️ It ALWAYS re-clamps. `clampPosition` is not an optimisation applied on the eviction
    // path — it is applied on every write, so no caller has to remember whether markers might
    // have been evicted since the position was captured.
    const setTurnPosition = useCallback((next: TurnPosition) => {
      turnPositionRef.current = clampPosition(turnMarkersRef.current, next);
    }, []);

    // Live session id for the input/resize callbacks (a ref so the handlers wired at
    // mount always see the current id without re-subscribing).
    const sessionIdRef = useRef<string | null>(null);
    // QoL-WP4 — true once a session has been spawned for this pane. The deferred-spawn
    // trigger effect consults this (via shouldSpawnOnActive) so the shell spawns on the
    // FIRST activation only — a re-activation (panel/center-stage switch-back) is inert.
    // Reset to false on a real teardown/relaunch so a fresh spawn is allowed again.
    const hasSpawnedRef = useRef(false);
    // The open door is spent once the first spawn commits; NOT reset by a relaunch (see below).
    const doorUsedRef = useRef(false);
    // M12 WP3 follow-up — the auto-resume CONSUME-ONCE latch. True once the fire has been
    // scheduled for this pane; the fire arm refuses to schedule a second one.
    //
    // ⚠️ THIS PANE NOW HAS FOUR LIFECYCLE FLAGS AND THEY ARE NOT INTERCHANGEABLE. Merging any
    // two of them re-introduces a shipped defect — read this before "simplifying":
    //
    //   • `cancelled` (per-run CLOSURE var in the spawn effect) — orphan de-dup. MUST stay a
    //     closure: each run needs its OWN flag so a spawn resolving after its run was torn down
    //     self-kills. A ref version leaked 2 live sessions per pane (see the spawn effect's
    //     LIFECYCLE block). It is `false` on a relaunch run, so it cannot express consume-once.
    //   • `hasSpawnedRef` (per-PANE ref) — spawn-once across `active` false→true edges.
    //     DELIBERATELY CLEARED by `handleRelaunch`, because a relaunch *should* spawn again.
    //   • `doorUsedRef` (per-PANE ref, declared above) — M18 WP1: the open DOOR is spent once
    //     the first spawn commits. NOT cleared by `handleRelaunch`: every later spawn is a
    //     relaunch, and a relaunch must not re-send `reconnect` (`relaunchIntent`).
    //   • `hasFiredRef` (per-PANE ref, this one) — inject-once for the pane's whole lifetime.
    //     NOT cleared by `handleRelaunch`: a relaunch should spawn again but must NOT re-type
    //     the slash command. That difference is the entire defect this latch fixes — the
    //     relaunch chain (clear `hasSpawnedRef` → nonce bump → spawn effect re-runs with
    //     `pendingAction` still set) fired `/session-restore` a second time, 1500 ms later,
    //     against a `.session.md` the first fire had already deleted.
    //
    // Why a ref and not a `pending_action` clear in the reducer: the reducer cannot know a spawn
    // happened, so clearing it needs a child→parent callback — and under StrictMode the
    // DISCARDED first run would fire that clear, leaving the surviving run with a null action
    // and no injection at all. Consume-once is a property of this pane's lifetime, so it lives
    // here. `pending_action` therefore stays non-null after the fire; see its doc comment in
    // `state/workspace.ts` for where the one-shot is actually enforced.
    const hasFiredRef = useRef(false);
    const [bridge, dispatch] = useReducer(bridgeReducer, initialBridgeState);

    // QoL-WP3 — imperative focus handle for the parent Workspace's visible-edge effect.
    // Null-safe: a no-op before the terminal mounts. Focus-ONLY (never writes to the PTY)
    // so a center-stage switch can't inject a spurious prompt line.
    // M6 WP3 — holds the latest fitAndResize so the imperative handle (defined here,
    // before fitAndResize) can call it without a reorder or a stale closure.
    const fitAndResizeRef = useRef<() => void>(() => {});
    // M13 WP3 P2.1 — same ordering trick as `fitAndResizeRef` above: `handleRelaunch` is
    // declared below this handle, so the ref lets the handle reach it without a reorder.
    const handleRelaunchRef = useRef<() => void>(() => {});
    // M13.5 WP3 P3.2 — record a marker at each TURN START.
    //
    // ⚠️ THE RAW EVENT STREAM, NOT THE STATUS MAP. `useWorkspaceStatus` folds updates into a
    // map keyed by workspace id, so consecutive events overwrite and "a turn started" is
    // UNRECOVERABLE from it ([[workspace-status-map-collapses-consecutive-events]] — whose
    // failure mode is a feature that silently never fires). A per-event consumer must tap the
    // event itself.
    //
    // ⚠️ AND IT MATCHES `is_turn_start`, NEVER `state`. `event_to_state` maps BOTH
    // `UserPromptSubmit` (a turn starts, once) and `PostToolUse` (a turn resumes, many times
    // per turn) to `running`, so keying on the state would plant a marker on every tool call —
    // hundreds in a measured p95 turn. That is the M13.5 WP2 CRITICAL's exact shape
    // ([[derived-state-is-not-a-proxy-for-its-event]]); the backend classifies, we match.
    //
    // Uses the shared `useTauriListen` seam, which owns the async-listen +
    // torn-down-before-resolve guard. Subscribing unconditionally and filtering inside keeps
    // the hook order stable; `markTurnStarts` gates the WORK, not the subscription.
    useTauriListen<WorkspaceStatusUpdate>(WORKSPACE_STATUS_EVENT, (event) => {
      // ⚠️ The predicate is `shouldRecordTurnStart`, NOT inline conditions. It was extracted so a
      // test can drive the CALLER's contract (arch.md's recurring "the machine is proven, the
      // caller is not" shape); re-inlining these guards silently removes that coverage.
      if (
        !shouldRecordTurnStart({
          markTurnStarts,
          paneWorkspaceId: workspaceId,
          payload: event.payload,
        })
      ) {
        return;
      }
      const term = termRef.current;
      if (!term) return;

      // ⚠️⚠️ `registerMarker` IS SOUND — probe-proven on a live CC pane 2026-08-25.
      //
      // ⚠️ WHICH BUFFER CC USES DEPENDS ON ITS `tui` SETTING (measured live 2026-12-24, CC 2.1.358):
      // `"default"` repaints the NORMAL buffer (markers and `scrollToLine` work); `"fullscreen"`
      // draws in the ALTERNATE screen, which has no scrollback, so a jump moves nothing. Two older
      // notes each claimed one of these for every session. `turnNavView` reads the buffer type at
      // run time and closes the controls there; never infer it from the setting.
      //
      // What actually broke the three live tests: `registerDecoration` is xterm PROPOSED API and
      // throws "You must set the allowProposedApi option to true to use proposed API" — a flag
      // this codebase never sets. The throw was SILENT because the call sat un-caught inside this
      // listener, so it presented as "nothing renders". Proven causal by A/B (same buffer, same
      // marker, flag off → throws / flag on → real decoration object).
      const marker = term.registerMarker();
      if (!marker) return;

      // ⚠️ THE DECORATION CALL IS DELIBERATELY REMOVED, NOT FIXED. Two options must BOTH be set
      // for a ruler tick (`allowProposedApi` AND terminal-level `overviewRuler.width`), and even
      // with both the ruler canvas painted ZERO pixels in the probe — likely because the overview
      // ruler is CANVAS-based while this app is DOM-renderer-only by hard architectural rule.
      // That question is OPEN, not refuted (`wbs.md` → WP3). The re-spec's chosen affordance is a
      // prev/next BUTTON PAIR, which needs no gutter tick at all — so re-adding a decoration
      // here would re-introduce a silent throw for a visual nothing. Markers alone drive
      // `scrollToLine`.

      // Drop markers xterm has already disposed (their lines left the scrollback) so the list
      // cannot grow without bound across a long session.
      turnMarkersRef.current = compact([...turnMarkersRef.current, marker]);
      // Turn attribution — did the supervisor start this turn? Claimed here, at the one place a
      // turn-start marker is created, so every tagged turn has exactly one marker.
      const origin = claimTurnOrigin?.() ?? null;
      if (origin) turnOriginsRef.current.set(marker.id, origin);
      pruneTags(turnOriginsRef.current, turnMarkersRef.current);
      // AC-6 — a new turn means the reader is back at "now", so selection snaps to the newest
      // start rather than continuing from wherever they had stepped back to. Through the ONE
      // setter, so this write is re-clamped like every other.
      setTurnPosition(positionAtNewest);
      // ⚠️ Tell the parent, and hand it the FRESH nav state. Without this edge the controls
      // cannot learn that a new turn made a previously-empty list non-empty — the shipped defect
      // (see `onTurnNavChange`'s docs). Passing the state rather than making the parent
      // poll is what keeps AC-4's disabled ends correct without a re-render loop.
      // `useTauriListen` holds this handler in a latest-ref, so no separate ref is needed here.
      onTurnNavChange?.(turnNavView());
    });

    useImperativeHandle(
      ref,
      () => ({
        focus: () => termRef.current?.focus(),
        scroll: (lines: number): TerminalScrollResult => {
          const term = termRef.current;
          if (!term) return { kind: "absent" };
          // xterm keeps the active mouse ENCODING private; read it defensively (`null` = unknown,
          // which `wheelTick` treats as SGR).
          const encoding =
            (
              term as unknown as {
                _core?: { coreMouseService?: { activeEncoding?: string } };
              }
            )._core?.coreMouseService?.activeEncoding ?? null;
          const plan = planTerminalScroll(
            {
              bufferType: term.buffer.active.type,
              mouseTracking: term.modes.mouseTrackingMode,
              encoding,
              rows: term.rows,
              cols: term.cols,
            },
            lines,
          );
          if (plan.kind !== "viewport") return plan;
          const before = term.buffer.active.viewportY;
          term.scrollLines(lines);
          return term.buffer.active.viewportY !== before
            ? { kind: "moved" }
            : { kind: "still" };
        },
        refit: () => fitAndResizeRef.current(),
        setFontSize: (px: number) => {
          const term = termRef.current;
          if (!term) return;
          term.options.fontSize = px;
          // Re-fit after the cell size changes so cols/rows + the PTY stay correct.
          fitAndResizeRef.current();
        },
        relaunch: () => handleRelaunchRef.current(),
        stepTurn: (direction) => {
          const term = termRef.current;
          if (!term || isFullscreen(term)) return false;
          // Compact FIRST so a disposed marker can neither be selected nor shift the indices
          // the position is expressed in. Both the step and the scroll then see one list.
          turnMarkersRef.current = compact(turnMarkersRef.current);
          pruneTags(turnOriginsRef.current, turnMarkersRef.current);
          const stepped = stepTurn(
            turnMarkersRef.current,
            turnPositionRef.current,
            direction,
          );
          setTurnPosition(stepped.position);
          // ⚠️ Geometry is read HERE, at call time, and passed as a VALUE — never read inside
          // the model. `buffer.active.length` grows as CC writes and `rows` changes on resize,
          // so a cached viewport would clamp against a stale ceiling.
          const target = scrollTargetFor(
            turnMarkersRef.current,
            turnPositionRef.current,
            { length: term.buffer.active.length, rows: term.rows },
          );
          if (target === null) return false;
          term.scrollToLine(target);
          return true;
        },
        turnNavState: () => turnNavView(),
      }),
      // `setTurnPosition` and `turnNavView` are the only non-ref values the handle closes over.
      // Both are `useCallback([])`-stable, so listing them cannot re-create the handle — but
      // listing them keeps `exhaustive-deps` honest rather than silencing the rule, which is what
      // would hide a genuinely unstable dependency added here later.
      [setTurnPosition, turnNavView],
    );
    // Spawn trigger. The spawn effect keys on THIS (not `bridge.phase`) so the
    // spawning→live dispatch does NOT re-run the effect — which previously fired the
    // effect's cleanup and tore down the `cc-output` listener mid-spawn. For a
    // continuously-emitting process (CC) the lost listener was masked by later output;
    // for a one-shot emitter (the WP9 shell, whose prompt flushes exactly once via
    // `cc_ready`) the flushed prompt landed after the listener was gone → permanently
    // blank pane (incident-terminal-blank-cursor). Bumping this nonce is the sole
    // re-spawn signal; the listener now lives for the session's lifetime, torn down
    // only on a real teardown (unmount, active→false, projectPath/command change, relaunch).
    const [spawnNonce, setSpawnNonce] = useState(0);

    // The spawn effect must fire ONLY when the spawn conditions change (phase / path /
    // command / active) — NOT when a parent re-render hands us a new `onSessionId` arrow
    // identity. Re-running the spawn on callback-identity churn was firing multiple
    // `invoke(spawnCommand)` calls before the first resolved, leaking duplicate sessions
    // (telemetry: 3 CC sessions for one pane — the real root cause, latent since WP7 since
    // Workspace passes an inline `onSessionId` arrow). Hold it in a ref so the spawn body
    // reads the latest without the spawn effect depending on its identity.
    const onSessionIdRef = useRef(onSessionId);
    useEffect(() => {
      onSessionIdRef.current = onSessionId;
    }, [onSessionId]);

    // M14 WP0 — same ref-mirroring reason as `onSessionIdRef` directly above: the `onData`
    // handler is wired ONCE inside the terminal effect, so a prop read directly there would
    // freeze at the identity it had on first mount. Workspace passes an inline arrow.
    // M17 WP5 — latest-ref, like `onInputForwarded`: the fire reads it when its timer wakes, and a
    // prop dep would re-run the spawn effect on every parent render.
    const onAutoResumeWithheldRef = useRef(onAutoResumeWithheld);
    useEffect(() => {
      onAutoResumeWithheldRef.current = onAutoResumeWithheld;
    }, [onAutoResumeWithheld]);
    // Read through a ref at copy time: the OSC 52 handler is registered once per terminal.
    const onCopyFailedRef = useRef(onCopyFailed);
    useEffect(() => {
      onCopyFailedRef.current = onCopyFailed;
    }, [onCopyFailed]);
    // Read through a ref at switch time: the buffer listener is registered once per terminal.
    const onTurnNavChangeRef = useRef(onTurnNavChange);
    useEffect(() => {
      onTurnNavChangeRef.current = onTurnNavChange;
    }, [onTurnNavChange]);
    const onInputForwardedRef = useRef(onInputForwarded);
    useEffect(() => {
      onInputForwardedRef.current = onInputForwarded;
    }, [onInputForwarded]);

    // Re-launch / Retry: kill any lingering backend session, then flip the bridge to
    // "spawning". The ended/failed run's listeners were already disposed by that run's
    // effect cleanup, so we only kill the backend here. We do NOT bump the nonce directly —
    // clearing the spawn-once latch + resetting the phase to "spawning" lets the single
    // deferred-spawn trigger effect (QoL-WP4) fire the nonce bump on the phase transition,
    // so relaunch and first-spawn share ONE nonce-bump path (no risk of a double bump →
    // double spawn). Relaunch is always clicked on an on-screen pane, so `active` is true
    // and the trigger fires immediately.
    const handleRelaunch = () => {
      const sid = sessionIdRef.current;
      if (sid) void invoke("cc_kill", { sessionId: sid }).catch(() => {});
      sessionIdRef.current = null;
      // Clear the spawn-once latch so the trigger effect treats this as a fresh first-spawn.
      hasSpawnedRef.current = false;
      dispatch({ type: "relaunch" });
    };
    // M13 WP3 P2.1 — keep the imperative-handle ref pointing at the live handleRelaunch, so
    // Recycle drives the SAME path the Relaunch button does. Assignment-on-render, mirroring
    // `fitAndResizeRef.current = fitAndResize` below.
    //
    // ⚠️ **Reconciled 2026-08-18 (paydown WP3) with `Workspace.tsx`'s opposite-sounding rule.**
    // `Workspace.tsx` documents render-phase ref assignment as an eslint ERROR and routes its
    // `ccSessionIdRef` through an effect instead. Both are correct, because they are different
    // kinds of ref, and THIS is the discriminator:
    //   • An **imperative-handle forwarding ref** (this one and `fitAndResizeRef`) exists only so
    //     a `useImperativeHandle` method can reach a callback declared later in the body. It is
    //     never read during render and never feeds rendered output, so a render-phase write has
    //     nothing to be inconsistent with.
    //   • A **latest-value ref** (`Workspace.tsx`'s `ccSessionIdRef`) mirrors a prop that a
    //     long-lived closure polls. There a render-phase write IS the bug the rule names: it can
    //     land for a render React later discards, so the closure reads a value that was never
    //     committed. Those go in an effect.
    // ⚠️ Do NOT "fix" this into an effect by analogy, and do NOT move `Workspace.tsx`'s back out
    // of one. If you add a ref here, classify it first.
    handleRelaunchRef.current = handleRelaunch;

    // Fit the terminal to its container and push the resulting cols/rows to the PTY.
    // The single chokepoint for size sync — used by mount, ResizeObserver, and the
    // post-spawn sync, so CC always gets the *real* fitted size (not the 80x24 the
    // PTY was opened at). Guards against the display:none (zero-size) case.
    const fitAndResize = useCallback(() => {
      const host = hostRef.current;
      const term = termRef.current;
      const fit = fitRef.current;
      if (!host || !term || !fit || host.offsetParent === null) return;
      fit.fit();
      const sid = sessionIdRef.current;
      if (!sid) return;
      void invoke("cc_resize", {
        sessionId: sid,
        cols: term.cols,
        rows: term.rows,
      }).catch(() => {});
    }, []);
    // Keep the imperative-handle ref pointing at the live fitAndResize (stable here
    // since the callback deps are []; assignment-on-render is fine for a ref).
    fitAndResizeRef.current = fitAndResize;

    // Mount the xterm terminal once per workspace; wire keystrokes + resize. This
    // effect does NOT depend on the session — it owns the terminal for the pane's
    // lifetime (the "all workspaces stay mounted" rule).
    useEffect(() => {
      const host = hostRef.current;
      if (!host) return;

      const term = new Terminal({
        // M6 WP4 — seed from the persisted terminal zoom (default 11, matching the
        // historical hardcode) so the terminal mounts at the last-chosen size with
        // no flash-then-jump. Live changes go through the setFontSize handle.
        fontSize: loadTerminalFontSize(),
        // ⚠️ A "PREMISE INVALIDATED" NOTE STOOD HERE AND WAS ITSELF VOID — do not restore it.
        // It claimed the CC pane is an alternate-buffer TUI that accumulates no normal-buffer
        // scrollback, so this raise was paid for nothing. MEASURED FALSE on a live pane
        // 2026-08-25: the pane is in the NORMAL buffer and accumulates real scrollback — one
        // "print 1..120" turn took `buffer.length` 68 → 146 and `baseY` 0 → 78. The OQ-1
        // rationale below therefore STANDS ON ITS MERITS and is a genuine memory-vs-reach
        // tradeoff, not an accident. (Still the operator's call to re-tune; it is no longer
        // resting on a false premise.)
        // M13.5 WP3 P3.1 — raised 1000 → 10000 so a long turn's START stays reachable by the
        // turn-marker jump. Measured on this project's own 1857 turns: p90 = 257 events,
        // p95 = 378, max = 1239 — comfortably capable of emitting >1000 lines, so at 1000 a
        // turn could evict its own start WHILE STILL RUNNING, breaking the jump on exactly
        // the turns that motivated it. Operator's call at spec (OQ-1).
        //
        // ⚠️ 10000 is a larger bound, NOT an unbounded one — eviction is still reachable, and
        // `turnMarkers.ts` treats a disposed marker as a normal state rather than an error.
        // ⚠️ This does NOT change the filmstrip/PiP mirror cost: the mirror's own
        // `scrollback: 40` below is a `serializeAsHTML()` OPTION (last-40-rows of this same
        // buffer), not a second Terminal config, so it is unaffected by this number.
        scrollback: 10000,
        cursorBlink: true,
        // Explicit DARK theme (dark-mode-only project): light fg on a near-black bg. This
        // also drives the filmstrip mirror's colors — serializeAsHTML() emits each cell
        // with these fg/bg values, so the mirror reads as dark too (P3 verify-human: the
        // default theme rendered dark-on-white in the mirror tile). #1e1e1e matches the
        // editor/diff surfaces.
        theme: {
          background: "#1e1e1e",
          foreground: "#d4d4d4",
          cursor: "#d4d4d4",
        },
        // M18 WP2.5 — Option+drag always makes a native xterm selection, even while the pane's
        // program has mouse reporting on (a remote pane's tmux, `mouse on`), so it copies with
        // Edit → Copy like a local pane. A plain drag on a remote pane is tmux's copy, which
        // reaches the Mac through the OSC 52 handler below.
        macOptionClickForcesSelection: true,
        // DOM renderer is the default; no WebGL addon loaded.
      });
      const fit = new FitAddon();
      term.loadAddon(fit);
      // M4 WP3 P3 — SerializeAddon feeds the filmstrip's live ~1 fps background mirror.
      // Only the primary CC pane (cc_spawn, the workspace's left half) registers; the
      // WP9 second-terminal sub-panel (term_spawn) is not the workspace's mirror source.
      const serialize = new SerializeAddon();
      term.loadAddon(serialize);
      term.open(host);
      // M18 WP2.5 — OSC 52 → this Mac's clipboard, WRITE ONLY (a read query is never answered).
      // Every pane registers it, local and remote, CC and the second terminal (R-d): a local
      // program could already write the clipboard with `pbcopy`. `term.dispose()` disposes it.
      // paydown-2026-11-27 WP8 — a refused or failed copy is told to the workspace.
      const copyFailed = (notice: string) => onCopyFailedRef.current?.(notice);
      registerOsc52(term, copyFailed);
      termRef.current = term;
      fitRef.current = fit;
      // Claude Code enters or leaves its fullscreen view: the turn controls close or reopen.
      // `term.dispose()` disposes the listener.
      term.buffer.onBufferChange(() =>
        onTurnNavChangeRef.current?.(turnNavView()),
      );
      if (spawnCommand === "cc_spawn") {
        // The mirror must TAIL the latest output. serializeAsHTML anchors at the BOTTOM of
        // the buffer (active screen + `scrollback` rows of history), so a small positive
        // scrollback always captures the newest rows — even for a backgrounded terminal
        // whose on-screen viewport (ydisp) is parked and does NOT auto-advance while its
        // renderer is paused off-viewport. scrollback:0 froze the mirror once output scrolled
        // past the initial screen (P3 verify-human: "doesn't tail the bottom"); a ~40-row
        // tail keeps it current and the tile clips to show the bottom (App.css).
        // includeGlobalBackground:true → the block carries the dark bg (#1e1e1e) so the tile
        // is dark, not white (P3 verify-human dark-theme fix).
        //
        // trimTrailingBlankRows: serializeAsHTML emits the FULL active screen (~40 rows) even
        // when a fresh session has only ~10–20 real rows — the trailing rows are blank. Since
        // the mirror node is BOTTOM-anchored (App.css / pip.css), a block whose last rows are
        // blank pushes the real content up under the tile header (the CC banner was occluded
        // at session start — SURFACE-2026-06-25). Trimming trailing blanks makes the block end
        // at real content, so it "fills from the bottom first" and STILL tails once output
        // overflows. This is the single shared serialize seam → both the filmstrip and the PiP
        // (via mirrorFrame) inherit the fix with no per-surface change.
        registerTerminalSerializer(workspaceId, () =>
          trimTrailingBlankRows(
            serialize.serializeAsHTML({
              scrollback: 40,
              includeGlobalBackground: true,
            }),
          ),
        );
      }

      // CANONICAL rAF-fit-focus rationale (the post-spawn + on-active sites below
      // back-reference here): fit AFTER layout settles. On first mount the flex/grid
      // cell may not have its final width during the synchronous effect, so a
      // synchronous fit() computes a too-narrow size (the 80-col bug). rAF defers until
      // the browser has laid out; we focus in the same frame.
      const raf = requestAnimationFrame(() => {
        fit.fit();
        term.focus();
      });

      // Keystrokes → cc_input (base64). The session id is read from the ref so this
      // handler, wired once, always targets the current session.
      const onDataDisposable = term.onData((data) => {
        // M14 WP0 — the routing decision lives in `routeCcInput`, a pure function, so the
        // ordering property it carries is a VALUE a test can assert rather than a shape a
        // source-text guard can only approximate (`ccInputRouting.ts` explains which property
        // and why `?raw` cannot express it).
        //
        // ⚠️ This is the ONLY caller that feeds the watermark. `injectCommand` writes through
        // `cc_inject` (M17 WP3) and never routes through xterm, which is what stops the
        // supervisor suppressing itself (AC-7).
        const sid = sessionIdRef.current;
        const routing = routeCcInput(data, sid, encodeBase64);

        // ⚠️ Fed unconditionally and FIRST — input typed at a pane whose session died is still
        // unsent input the operator can see on screen.
        onInputForwardedRef.current?.(routing.toWatermark);

        if (routing.toPty === null) return;
        void invoke("cc_input", {
          sessionId: sid,
          data: routing.toPty,
        }).catch(() => {
          // Input after the session died is benign — the exit event drives the UI.
        });
      });

      const observer = new ResizeObserver(() => {
        fitAndResize();
      });
      observer.observe(host);

      return () => {
        cancelAnimationFrame(raf);
        observer.disconnect();
        onDataDisposable.dispose();
        if (spawnCommand === "cc_spawn") {
          unregisterTerminalSerializer(workspaceId);
        }
        term.dispose();
        termRef.current = null;
        fitRef.current = null;
        // QoL-WP1 — PER-PANE KILL ON UNMOUNT. Closing a workspace genuinely REMOVES it
        // from the WorkspaceList array, so its <Workspace> truly unmounts (the explicit
        // EXCEPTION to "all workspaces stay mounted" — a center-stage switch only flips
        // display, never unmounts). Reaping the backend PTY here makes that one change
        // reap BOTH this workspace's left CC pane (cc_spawn) AND its WP9 second-terminal
        // pane (term_spawn) generically — both are XtermPane instances — without lifting
        // the second-terminal's session id up to App (it's owned here). Best-effort: a
        // kill failure must not block the unmount (mirrors kill_all's best-effort posture).
        //
        // STRICTMODE-SAFE: under React 19 StrictMode (dev) this mount effect runs
        // mount→cleanup→remount. The throwaway first mount sets sessionIdRef to the session
        // IT spawned (via the spawn effect), so this cleanup kills THAT session, and the
        // real remount spawns a fresh one — no surviving session is killed. (The spawn
        // effect's per-run `cancelled` self-kill already covers the spawn-resolves-after-
        // cleanup race.) This also closes the latent WP7 gap: before, a session outlived
        // its pane until window-close kill_all; now an unmount reaps it immediately.
        const sid = sessionIdRef.current;
        if (sid) {
          void invoke("cc_kill", { sessionId: sid }).catch((err) => {
            // Surfaced, never silently swallowed (the WP6 IPC-error lesson); does not block.
            console.error(`cc_kill on unmount failed for ${sid}:`, err);
          });
          sessionIdRef.current = null;
        }
      };
    }, [workspaceId, fitAndResize, spawnCommand, turnNavView]);

    // Spawn (and re-spawn on relaunch) the session. Keyed ONLY on `spawnNonce` (+ path /
    // command). The nonce is bumped by exactly two callers: the deferred-first-spawn trigger
    // effect below (once, on the first activation) and `handleRelaunch`. The initial mount
    // value `spawnNonce === 0` is the "not yet triggered" sentinel and spawns nothing — so
    // a hidden terminal panel costs no shell, and the always-active CC pane spawns via the
    // trigger effect's first bump (not an implicit mount spawn). This removes `active` from
    // this effect's deps entirely (QoL-WP4): a re-activation can no longer re-run it (which
    // re-spawned a fresh shell + tore the listeners down → lost history + stacked prompts).
    //
    // LIFECYCLE (this file's back-loops were all about this — read before editing):
    //  - The per-run closure `cancelled` flag is the de-dup primitive and MUST stay a
    //    closure var, not a ref: each effect run captures its own `cancelled`; its cleanup
    //    sets THAT run's flag, so a spawn whose `await` resolves after its run was torn
    //    down (StrictMode mount→cleanup→remount, a nonce re-run, or a real unmount)
    //    self-kills its orphan and attaches nothing — exactly one session survives. A
    //    ref-based latch was tried and leaked 2 live sessions per pane (a later run reset
    //    the ref before the first spawn resolved). Do not "simplify" to a ref.
    //  - The shell's one-shot prompt is not lost: the backend BUFFERS output until
    //    `cc_ready`, AND this effect no longer re-runs on the spawning→live dispatch
    //    (it keys on `spawnNonce`, not `bridge.phase`), so the cleanup does NOT tear the
    //    `cc-output` listener down mid-spawn. The listener stays attached when `cc_ready`
    //    flushes the buffered prompt, so a one-shot emitter (the WP9 shell) paints. Keying
    //    on `bridge.phase` previously re-ran the effect at "spawned", whose cleanup
    //    unlistened before the fire-and-forget flush arrived → blank pane
    //    (incident-terminal-blank-cursor). Backend buffer-and-flush is necessary but not
    //    sufficient; the listener must also survive the phase transition.
    useEffect(() => {
      // spawnNonce === 0 is the pre-trigger sentinel: nothing spawns until the deferred
      // trigger effect (or relaunch) bumps it. This is what defers the terminal panel and
      // serializes the CC pane's first spawn through the same single path.
      if (spawnNonce === 0) return;
      let unlistenOutput: UnlistenFn | undefined;
      let unlistenExit: UnlistenFn | undefined;
      let cancelled = false;
      // M12 WP3 Phase 4 — the auto-resume fire timer, per-run like `cancelled` (NOT a ref:
      // this file documents at length why a shared ref is wrong across StrictMode runs).
      let fireTimer: ReturnType<typeof setTimeout> | undefined;

      async function spawn() {
        try {
          // ⚠️ P4.6 — `intent` CROSSES THE IPC BOUNDARY HERE, and its absence was the defect.
          // Before this, the call was `{ projectPath }` alone, so the backend re-derived the
          // auto-resume argv arm from the unclean flag with no knowledge of which door was used
          // — and the `⏵` no-fire door resumed anyway. The frontend's `pendingAction` governs
          // only the inject arm, which is why the gap was invisible to it and to every test.
          //
          // Sent for `cc_spawn` only: `term_spawn` (the WP9 shell) has no resume arm and its
          // Rust command takes no such parameter, so passing it would be a wire error.
          // M17 WP3 — a remote CC pane invokes `cc_spawn_remote` (same args); see `spawnCommandFor`.
          const sessionId = await invoke<string>(
            spawnCommandFor(spawnCommand, projectPath),
            takeSpawnArgs(
              spawnCommand,
              projectPath,
              openIntent,
              spawnIntentRef,
              doorUsedRef.current,
            ),
          );
          if (cancelled) {
            // This effect run was torn down (unmount, or a nonce/path/command re-run) before
            // the spawn resolved — kill the orphan we just created and attach nothing. This
            // per-run closure flag is the StrictMode-correct de-dup primitive (WP7): run 1
            // spawns S1, its cleanup sets cancelled1=true, so when S1 resolves it self-kills
            // and only the surviving run's session lives. A ref cannot do this (run 2 would
            // reset it before S1 resolves) — that mistake leaked 2 live sessions per pane.
            void invoke("cc_kill", { sessionId }).catch(() => {});
            return;
          }
          sessionIdRef.current = sessionId;
          onSessionIdRef.current?.(sessionId);

          unlistenOutput = await listen<string>(
            `cc-output-${sessionId}`,
            (event) => {
              termRef.current?.write(decodeBase64(event.payload));
            },
          );
          unlistenExit = await listen(`cc-exit-${sessionId}`, () => {
            dispatch({ type: "exited" });
          });

          if (cancelled) {
            // Torn down between the awaits — dispose what we attached + kill.
            unlistenOutput?.();
            unlistenExit?.();
            void invoke("cc_kill", { sessionId }).catch(() => {});
            return;
          }

          // QoL-WP4 — the spawn has fully committed (session id minted, listeners attached,
          // not cancelled). Latch spawned NOW so the deferred-spawn trigger effect never
          // fires a second spawn on a later active false→true edge (the switch-back that
          // lost history). A cancelled/self-killed run never reaches here, so the latch is
          // only set for a session that actually survives.
          hasSpawnedRef.current = true;
          // M18 WP1 — the door has now been used. Unlike `hasSpawnedRef`, `handleRelaunch` never
          // clears this, so every later spawn of the pane is a relaunch (`relaunchIntent`).
          doorUsedRef.current = true;

          // Listeners attached — flush the backend's pre-subscription backlog (the shell's
          // one-shot prompt was buffered since spawn) + switch to live. The `spawned`
          // dispatch below no longer re-runs this effect (deps key on `spawnNonce`, not
          // `bridge.phase`), so this listener stays attached to receive the flush.
          void invoke("cc_ready", { sessionId }).catch(() => {});

          dispatch({ type: "spawned", sessionId });

          // The PTY was opened at a default 80x24; sync it to the real fitted size now
          // that we have a session id, and refocus so the freshly live terminal takes
          // keystrokes. rAF for the same layout-timing reason as the mount fit above.
          requestAnimationFrame(() => {
            fitAndResize();
            termRef.current?.focus();
          });

          // ── M12 WP3 Phase 4 — THE AUTO-RESUME FIRE (the inject arm) ──────────────
          //
          // ⚠️ NOT fired on `cc_ready` above, despite that being the obvious-looking hook.
          // Phase 1 measured injection at that moment NOT-EXECUTED 5/5: `cc_ready` is
          // Claudesk's own frontend-listener handshake, not a signal that CC's TUI has
          // started reading keystrokes. See `autoResumeFire.ts` for the full delay table —
          // 1500 ms is a ~4× margin over a measured 350 ms flake point, not a round number.
          //
          // ⚠️ The decision is RE-CHECKED inside the timer, not captured at schedule time.
          // 1500 ms is long enough for the user to close the workspace, switch away, or
          // relaunch; `cancelled` is this run's own closure flag (the same one the spawn
          // uses to self-kill orphans), so a torn-down run injects nothing. Writing into a
          // replaced session would type a slash command into a live conversation.
          //
          // ⚠️ The timer is cleared in the effect cleanup — without that, StrictMode's
          // mount→unmount→remount would leave a live timer from the discarded first run.
          //
          // ⚠️ CONSUME-ONCE lives here, in `shouldScheduleFire`, NOT in the timer's
          // `shouldInject` check. A relaunch clears `hasSpawnedRef` → the trigger effect bumps
          // the nonce → THIS effect re-runs with `pendingAction` unchanged (it is a prop; the
          // reducer never clears it). The timer-time `cancelled` flag is a fresh per-run closure
          // var and is `false` on that run, so it cannot stop a second fire. The latch is set
          // BEFORE the timer is created, so two effect runs racing to schedule cannot both win.
          if (
            shouldScheduleFire({
              action: pendingAction,
              hasFired: hasFiredRef.current,
            })
          ) {
            hasFiredRef.current = true;
            fireTimer = setTimeout(() => {
              // paydown-2026-11-08 WP5 — `fireAutoResume` reads CC's folder trust FIRST and
              // withholds on an untrusted folder, where the injected `\r` would answer CC's
              // trust dialog with its default "No, exit". `isCancelled` is a closure over THIS
              // run's `cancelled`, read after that await, never a captured value.
              //
              // ⚠️ NO error dispatch on failure. An injection miss must NOT be surfaced as
              // `spawn-failed`: that would replace a perfectly working terminal with an
              // error overlay over a command the user can simply type themselves. The
              // operator-settled surfacing is `console.warn` always (inside
              // `injectCommand` / `fireAutoResume`), and the terminal itself is the evidence —
              // the user is at a live prompt. A toast belongs only on a genuine backend
              // fault, so no spawn-failure handler is passed. The ONE exception (M17 WP5,
              // operator ruling): a REMOTE folder whose trust withheld the command hands its
              // notice up through `onWithheld`, because its picker row could not warn first.
              void fireAutoResume({
                action: pendingAction,
                sessionId,
                projectPath,
                isCancelled: () => cancelled,
                // M17 WP5 — a REMOTE folder's withheld command is said in the workspace toast.
                onWithheld: (notice) =>
                  onAutoResumeWithheldRef.current?.(notice),
              });
            }, FIRE_DELAY_MS);
          }
        } catch (err) {
          if (cancelled) return;
          dispatch({ type: "spawn-failed", errorMsg: String(err) });
        }
      }
      void spawn();

      return () => {
        cancelled = true;
        // ⚠️ M12 WP3 Phase 4 — clear the auto-resume fire timer. Without this, StrictMode's
        // mount→unmount→remount leaves the DISCARDED first run's timer live: it would wake
        // 1500 ms later and inject into a session this run already self-killed. `cancelled`
        // alone would stop the write, but leaving a timer pending is the kind of loose end
        // that becomes a real leak the moment someone adds state to the callback.
        if (fireTimer !== undefined) clearTimeout(fireTimer);
        unlistenOutput?.();
        unlistenExit?.();
      };
      // The re-spawn trigger set comes from `spawnTriggerDeps` (single source of truth,
      // unit-tested in spawnTrigger.test.ts): `spawnNonce`, `projectPath`, `spawnCommand`.
      // `bridge.phase` is deliberately EXCLUDED — re-adding it re-runs the effect on
      // spawning→live and tears down the listener (the blank-pane incident). `active` is
      // ALSO EXCLUDED (QoL-WP4): a re-activation (panel/center-stage switch-back) must NOT
      // re-run this effect — that re-spawned a fresh shell + tore the listeners down (lost
      // history + stacked prompts). Deferred FIRST-spawn is driven instead by the
      // `[active]`-keyed trigger effect below, which bumps `spawnNonce` once via
      // `shouldSpawnOnActive`. `fitAndResize` is a stable useCallback appended only to
      // satisfy exhaustive-deps; it is not a re-spawn trigger.
      // `pendingAction` is ALSO EXCLUDED: the reducer never clears it, and re-fire is governed
      // by the consume-once latch (`shouldScheduleFire` + `hasFiredRef`), not by this list.
      // `openIntent` is ALSO EXCLUDED: it is the door the workspace was opened with and does not
      // change. A drive-mode apply's `turn-respawn` arrives by `spawnIntentRef` instead, read at
      // spawn time, so it never needs a re-run either (`spawnIntentRef` is a stable ref object).
      // The rule reports TWICE here, on the array and on its spread, so each line has its own disable.
      // eslint-disable-next-line react-hooks/exhaustive-deps -- deps come from spawnTriggerDeps (the unit-tested contract) + the stable fitAndResize callback
    }, [
      // eslint-disable-next-line react-hooks/exhaustive-deps -- the spread, as above
      ...spawnTriggerDeps({ spawnNonce, projectPath, spawnCommand }),
      fitAndResize,
    ]);

    // QoL-WP4 — DEFERRED FIRST-SPAWN trigger. The spawn effect above no longer depends on
    // `active` (so a re-activation can't re-run it). This tiny effect carries the deferral:
    // on the first edge where the pane is active AND no session exists yet
    // (`shouldSpawnOnActive`), it bumps `spawnNonce` to fire exactly one spawn. Subsequent
    // active false→true edges are inert because `hasSpawnedRef` is now true. The
    // always-active CC pane spawns at mount (active=true, hasSpawned=false → one bump);
    // the deferred terminal pane spawns on its first reveal. A relaunch clears the latch +
    // bumps the nonce itself, so it does not rely on this effect.
    useEffect(() => {
      if (
        shouldSpawnOnActive({ active, hasSpawned: hasSpawnedRef.current }) &&
        bridge.phase === "spawning"
      ) {
        setSpawnNonce((n) => n + 1);
      }
    }, [active, bridge.phase]);

    // Repaint on becoming active. A pane hidden with display:none has zero size, so xterm
    // output written/laid-out while hidden is degenerate; on reveal we refit (recompute
    // cols/rows for the now-real width) + push the size to the PTY (SIGWINCH → the shell
    // repaints its prompt) and refocus. rAF for the same layout-timing reason as the mount
    // fit above. No-op for the always-active CC pane (active never flips, so this fires
    // once at mount — harmless, same as the post-spawn rAF).
    useEffect(() => {
      if (!active) return;
      const raf = requestAnimationFrame(() => {
        fitAndResize();
        termRef.current?.focus();
      });
      return () => cancelAnimationFrame(raf);
    }, [active, fitAndResize]);

    return (
      <div className="xterm-pane-wrap">
        <div
          className="xterm-pane"
          ref={hostRef}
          data-testid={testId}
          data-session-id={dataSessionId}
          // Clicking the pane focuses the xterm textarea so keystrokes register
          // (a fresh PTY pane in a WKWebview does not reliably auto-focus xterm).
          onMouseDown={() => termRef.current?.focus()}
        />
        {bridge.phase === "ended" && (
          <div className="cc-overlay" data-testid="cc-ended-overlay">
            <p className="cc-overlay-title">Session ended</p>
            <p className="cc-overlay-detail">
              The Claude Code session for this workspace has exited
              {bridge.exitCode !== null ? ` (code ${bridge.exitCode})` : ""}.
            </p>
            <button
              type="button"
              className="cc-overlay-button"
              data-testid="cc-relaunch"
              onClick={handleRelaunch}
            >
              Re-launch
            </button>
          </div>
        )}
        {bridge.phase === "error" && (
          <div className="cc-overlay" data-testid="cc-error-overlay">
            <p className="cc-overlay-title">{errorTitle}</p>
            <p className="cc-overlay-detail cc-overlay-error">
              {bridge.errorMsg ?? "Unknown error."}
            </p>
            <button
              type="button"
              className="cc-overlay-button"
              data-testid="cc-retry"
              onClick={handleRelaunch}
            >
              Retry
            </button>
          </div>
        )}
      </div>
    );
  },
);
