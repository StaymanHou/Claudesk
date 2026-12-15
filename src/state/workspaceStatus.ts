// M3 WP6 — Frontend mirror of the backend `workspace-status` channel.
//
// This module holds NO React and NO Tauri IPC — only the wire DTO type and the
// pure mapping/reducer logic the indicator renders from. Keeping it pure makes it
// unit-testable under vitest without a Tauri runtime (the WP5/WP7 frontend posture:
// pure logic is unit-tested, the `listen`/`invoke` wiring is verify-self/human).
//
// THE WIRE CONTRACT (fixed by WP4 — `status_broadcaster::WorkspaceStatusUpdate`):
// snake_case end-to-end, NO camelCase / kebab drift. The field names + the `state`
// literals below mirror the Rust serde shape VERBATIM, pinned on the backend by
// `dto_serde_shape_is_snake_case`. This is the M2 IPC-DTO lesson, now an arch.md
// convention. Do NOT rename these to camelCase or kebab — the boundary is the
// backend's shape; presentation (label/dot) is derived separately below.

/**
 * The CC lifecycle state as the backend emits it. snake_case `awaiting_input`
 * mirrors `WorkspaceState`'s serde rendering verbatim. This is the ONLY status
 * vocabulary: the kebab-case `WorkspaceStatus` on the `Workspace` model was written
 * and never read, and was deleted (paydown 2026-09-23 WP8, AE2).
 */
export type WireWorkspaceState =
  | "idle"
  | "running"
  | "awaiting_input"
  | "background_work"
  | "unknown";

/**
 * Why a workspace is SHOWN as needing the operator although its wire `state` says
 * otherwise — mirrors `status_broadcaster::Attention` (M16.5 WP4). A display overlay,
 * never a state: only {@link displayStateFor} reads it.
 */
export type WireAttention = "verify_human";

/**
 * M17 WP4 (AC-6) — a REMOTE workspace's terminal is not attached, so its dot cannot be trusted.
 * The TS mirror of Rust's `status_broadcaster::LinkOverlay`. A **display field** like `attention`:
 * surfaces show the last hue dimmed with a broken-link glyph, and nothing a guard reads changes.
 * ⚠️ `reconnecting` is the only status: WP4's reserved `detached` was removed at M17 WP5 (a
 * Detach closes the tile; there is no detached tile to mark).
 */
export interface WireLinkOverlay {
  status: "reconnecting";
  /** The host as a person would say it (`mini`), for the tooltip. */
  host: string;
}

/** The tooltip for a link overlay, in plain words (AC-6.2). */
export function linkOverlayTitle(link: WireLinkOverlay): string {
  return `Not connected to ${link.host}: reconnecting`;
}

/**
 * The payload of the `workspace-status` Tauri event — mirrors
 * `status_broadcaster::WorkspaceStatusUpdate` field-for-field, snake_case.
 * Optional fields are omitted on the wire when absent (backend
 * `skip_serializing_if = Option::is_none`), so they are `?` here.
 */
export interface WorkspaceStatusUpdate {
  workspace_id: string;
  state: WireWorkspaceState;
  /** Hook-side send time (epoch ms), if the event carried one. */
  last_event_at?: number;
  /** The event's prompt/message text, if present (telemetry for the surface). */
  last_output_snippet?: string;
  /**
   * The `Notification` subtype (`permission_prompt` / `idle_prompt` / …), if the
   * event carried one (QoL-WP2). Telemetry/diagnostic ONLY — the
   * AwaitingInput-vs-no-op decision is made BACKEND-side in
   * `status_broadcaster::event_to_state`, never here; this mirror exists so a
   * surface could show *why* (e.g. a tooltip) without re-deriving. The reducer
   * (`applyStatusUpdate`) keys only on `state` — it does NOT read this field.
   */
  notification_type?: string;
  /**
   * `true` iff this event is the one that **begins a CC turn** (`UserPromptSubmit`) —
   * M13.5 WP3, the turn-marker signal. Classified BACKEND-side in
   * `status_broadcaster::event_is_turn_start`; never re-derived here.
   *
   * ⚠️ **Consumers MUST match this field, never `state`.** `event_to_state` maps *two*
   * events to `"running"`: `UserPromptSubmit` (a turn starts — once) and `PostToolUse`
   * (a turn resumes after a tool call — many times per turn). Inferring "a turn started"
   * from `state === "running"` therefore fires on every tool call, which in a measured
   * p95 turn is hundreds of spurious markers. Same defect class as the M13.5 WP2
   * CRITICAL that read "a `Stop` arrived" off `state === "idle"`
   * (`[[derived-state-is-not-a-proxy-for-its-event]]`).
   *
   * ⚠️ **And it must be read off the RAW event stream, not the map.** `applyStatusUpdate`
   * folds by `workspace_id`, so consecutive events overwrite each other and "a turn
   * started" is unrecoverable from `WorkspaceStatusMap`
   * (`[[workspace-status-map-collapses-consecutive-events]]`). The reducer deliberately
   * does NOT read this field — like `notification_type`, it is per-event data that only a
   * per-event subscriber can use.
   *
   * Absent (omitted on the wire) means the same as `false`: an older or degraded payload
   * loses the turn marker rather than inventing one.
   */
  is_turn_start?: boolean;
  /**
   * `true` iff this event is the one that **ENDS a CC turn** (`Stop`) — M15 WP3, the
   * workflow supervisor's trigger. Classified BACKEND-side in
   * `status_broadcaster::event_is_turn_end`; never re-derived here.
   *
   * ⚠️ **Consumers MUST match this field, never `state`** — and the reason is sharper than
   * it is for `is_turn_start`. `event_to_state` maps `Stop` to **two** states: `"idle"`, and
   * `"background_work"` when the turn ended with background tasks outstanding. A consumer
   * asking "did a turn end?" by matching `state === "idle"` matches one of them and
   * **silently never fires** on the other — the shipped-CRITICAL shape from M13.5 WP2
   * (`[[derived-state-is-not-a-proxy-for-its-event]]`), whose failure mode is a hang, not
   * an error.
   *
   * ⚠️ **And it must be read off the RAW event stream, not the map** — `applyStatusUpdate`
   * folds by `workspace_id`, so two consecutive `Stop`s are indistinguishable in
   * `WorkspaceStatusMap` (`[[workspace-status-map-collapses-consecutive-events]]`). The
   * reducer deliberately does NOT read this field.
   *
   * Absent means the same as `false`.
   */
  is_turn_end?: boolean;
  /**
   * The CC session id this event came from — M15 WP3.
   *
   * ⚠️ **The disambiguator for two CC sessions in the SAME directory tree.** `workspace_id`
   * is derived from `cwd` by a **1:1** registry whose `resolve_cwd` returns a single id by
   * longest-path-ancestor match, so two sessions in one tree collapse onto one workspace
   * (`SURFACE-2026-08-21-STATUS-PATH-KEYS-ON-CWD-ALONE-COLLAPSING-SESSIONS`). This field was
   * already arriving at the hook and being dropped before the DTO; it is now on the wire so
   * a per-event consumer can address a turn by the session that produced it.
   *
   * Absent (omitted on the wire) when the hook payload carried no id — an empty string is
   * normalized to absent backend-side rather than presented as a real address.
   */
  session_id?: string;
  /**
   * The display overlay, if one is live (M16.5 WP4: the turn stopped at a verify-human
   * pause). Absent on every hook-derived update, so with the workflow gate OFF it never
   * appears.
   *
   * ⚠️ **Read it only through {@link displayStateFor}.** The close/quit guard
   * (`isActiveState`) and the respawn guard (`readyToRespawn`) read `state`, because a
   * verify-human pause has nothing in flight to protect (operator ruling Q1, "color only").
   */
  attention?: WireAttention;
  /**
   * The link overlay, while a REMOTE workspace's terminal is not attached (M17 WP4). Absent for
   * every local workspace and every attached remote one. ⚠️ Read it only through {@link linkFor}
   * (display surfaces and the pane's strip); guards keep reading `state`.
   */
  link?: WireLinkOverlay;
}

/** The Tauri event name — mirrors `status_broadcaster::commands::STATUS_EVENT`. */
export const WORKSPACE_STATUS_EVENT = "workspace-status";

/**
 * Presentation for a wire state: the human label + the dark-palette dot class.
 * The dot classes resolve to colors in App.css (dark-only — no light tokens).
 */
export interface StatusPresentation {
  label: string;
  dotClass: string;
}

/**
 * Pure map: wire state → indicator presentation. `unknown` is the honest
 * no-data default a surface shows before any hook event arrives (arch.md
 * failure mode) — never a guessed live state.
 */
export function statusPresentation(
  state: WireWorkspaceState,
): StatusPresentation {
  switch (state) {
    case "running":
      return { label: "Running", dotClass: "status-dot-running" };
    case "idle":
      return { label: "Idle", dotClass: "status-dot-idle" };
    case "awaiting_input":
      return { label: "Awaiting input", dotClass: "status-dot-awaiting" };
    case "background_work":
      // M13.5 WP2: CC returned control but a backgrounded job is still running.
      // "Working in background" (not "Background work") so the label reads as a state
      // the workspace is IN, matching the tense of "Running" / "Awaiting input".
      return {
        label: "Working in background",
        dotClass: "status-dot-background",
      };
    case "unknown":
      return { label: "Unknown", dotClass: "status-dot-unknown" };
  }
  // Two DIFFERENT protections, and collapsing them into one `default:` arm cost this
  // module its compile-time half (M13.5 WP2 review):
  //
  //  1. COMPILE-TIME exhaustiveness — the `never` assignment below fails `tsc` if a
  //     member of the closed `WireWorkspaceState` union has no `case`. The old
  //     `case "unknown": default:` pairing silently absorbed a new member instead, so a
  //     new state rendered as a grey "Unknown" dot with a green build. That is a SILENT
  //     wrong-colour, not a visible break, and it is exactly what happened to
  //     `background_work` until a test caught it. The Rust side gained the same guarantee
  //     this WP (`tray::aggregate_alarm`'s exhaustive match); this is the TS half.
  //  2. RUNTIME fallback — still required, and NOT redundant with (1): the state arrives
  //     over IPC from a separate process, so a string outside the union genuinely can
  //     reach here (a newer backend against an older webview). A surface must never crash
  //     on an unrecognized status, so it degrades to the honest Unknown dot.
  //
  // `never` gives (1) without giving up (2): the cast is unreachable for any declared
  // member, and the return after it is what runs for an undeclared one.
  const exhaustive: never = state;
  void exhaustive;
  return { label: "Unknown", dotClass: "status-dot-unknown" };
}

/**
 * One workspace's latest observation: its wire state plus the optional last
 * prompt/message snippet the event carried (surfaced as the status-dot tooltip).
 * The snippet is sticky-per-event — it reflects whatever the *last* event for
 * this workspace carried (so a later snippet-less event clears it; see
 * `applyStatusUpdate`). State is always present; snippet is `undefined` until an
 * event carries `last_output_snippet`.
 */
export interface WorkspaceStatusEntry {
  state: WireWorkspaceState;
  snippet?: string;
  /** The live display overlay, if any (M16.5 WP4). Cleared by the next update without one. */
  attention?: WireAttention;
  /** The live link overlay, if any (M17 WP4). The backend stamps it on every update while on. */
  link?: WireLinkOverlay;
}

/**
 * The live status map: `workspace_id` → its latest observation. A workspace not
 * present in the map has never received an event and is treated as `unknown` by
 * the reader (`stateFor` below) — the map only ever holds the last *observed*
 * entry, never a fabricated `unknown` one.
 */
export type WorkspaceStatusMap = Record<string, WorkspaceStatusEntry>;

export const emptyStatusMap: WorkspaceStatusMap = {};

/**
 * Pure reducer: fold an incoming `workspace-status` update into the map. Keys by
 * the wire's `workspace_id` verbatim (no renaming). Returns a new map (immutable
 * update) so React state setters see a fresh reference.
 */
export function applyStatusUpdate(
  map: WorkspaceStatusMap,
  update: WorkspaceStatusUpdate,
): WorkspaceStatusMap {
  return {
    ...map,
    [update.workspace_id]: {
      state: update.state,
      snippet: update.last_output_snippet,
      attention: update.attention,
      link: update.link,
    },
  };
}

/** The backend command a late-mounting surface reads once: `workspace_status_snapshot`. */
export const WORKSPACE_STATUS_SNAPSHOT_COMMAND = "workspace_status_snapshot";

/**
 * Pure reducer: fold the backend's `workspace_status_snapshot` (every open workspace's current
 * view) into a map a late-mounting surface began folding live events into AFTER subscribing
 * (2026-12-15: the PiP mounts long after the workspaces' last events, so quiet states read grey).
 *
 * ⚠️ A snapshot entry fills ONLY a workspace the map does not hold yet. The surface subscribes
 * first and fetches second, so a workspace already in the map got a live event since
 * subscribing, which is as new as the snapshot or newer (the snapshot reply can arrive after a
 * live event emitted after it was read). The map must start empty at subscribe for this to hold.
 */
export function applyStatusSnapshot(
  map: WorkspaceStatusMap,
  snapshot: readonly WorkspaceStatusUpdate[],
): WorkspaceStatusMap {
  let next = map;
  for (const update of snapshot) {
    if (!(update.workspace_id in next)) next = applyStatusUpdate(next, update);
  }
  return next;
}

/**
 * The state to render for a workspace id: its last observed state, or `unknown`
 * if no event has been observed for it yet. This is where the honest default
 * lives — absence in the map is `unknown`, not an error.
 */
export function stateFor(
  map: WorkspaceStatusMap,
  workspaceId: string,
): WireWorkspaceState {
  return map[workspaceId]?.state ?? "unknown";
}

/**
 * The state a status SURFACE should show for a workspace id (M16.5 WP4): `awaiting_input`
 * while a display overlay is live, otherwise {@link stateFor}. The TS mirror of Rust's
 * `status_broadcaster::display_state`, which the tray uses.
 *
 * ⚠️ **Display consumers only** — the filmstrip, the workspace header dot and the PiP. A
 * guard that protects in-flight work must keep reading {@link stateFor}, or a verify-human
 * pause would start prompting "busy" on close and refuse a drive-mode change.
 */
export function displayStateFor(
  map: WorkspaceStatusMap,
  workspaceId: string,
): WireWorkspaceState {
  // `!= null`, not `!== undefined`, defensively: serde omits `None`, but should a `null` ever
  // arrive it must not read as an overlay.
  return map[workspaceId]?.attention != null
    ? "awaiting_input"
    : stateFor(map, workspaceId);
}

/**
 * The live link overlay of a workspace id, or `undefined` (M17 WP4). ⚠️ Display only — the
 * filmstrip, the PiP and the pane's reconnecting strip. It changes neither {@link stateFor} nor
 * {@link displayStateFor}: the dot keeps its last hue (dimmed), and the guards' input is unchanged.
 */
export function linkFor(
  map: WorkspaceStatusMap,
  workspaceId: string,
): WireLinkOverlay | undefined {
  return map[workspaceId]?.link ?? undefined;
}

/**
 * The last prompt/message snippet observed for a workspace id, or `undefined`
 * if none was carried (or the workspace is unseen). Surfaced as the status-dot
 * tooltip so hovering a dot shows what CC last said — the indicator falls back
 * to the status label when this is absent.
 */
export function snippetFor(
  map: WorkspaceStatusMap,
  workspaceId: string,
): string | undefined {
  return map[workspaceId]?.snippet;
}
