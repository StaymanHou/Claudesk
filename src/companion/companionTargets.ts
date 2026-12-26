// M21 WP4 — what the companion link's commands act ON (arch §F), registered by the components
// that own each surface.
//
// The link bridge (`linkBridge.ts`) never reaches into a component: every command calls a handle
// that the owning component registered here, and that handle calls the SAME function the
// matching Claudesk control calls (the header's clear / restore buttons, ⌘⇧digit, ⌘⇧N). So the
// phone and the Mac cannot drift apart, and a background workspace (`inert`, `display:none`)
// answers exactly like the center stage: nothing here depends on real DOM focus or on rAF.
//
// - A workspace's `workspace` handle is registered for as long as it is mounted, so "no handle"
//   IS "no such workspace open" (`unknown_workspace`).
// - App registers the app-level handle (promotion, the picker) once.
//
// ⚠️ Not the phone's alone: the desktop's `restoreFocus` (`PickerOverlay.tsx`, also the Phone sheet)
// calls `centerStage()` + `focusTerminal()`, so registration must never depend on the link being on.
//
// A tiny registry, not React state: the bridge reads it at request time.

import type { CompanionCommand } from "./companionStore";
import type { OpenHandler, RowGate } from "../components/picker/openRow";
import type { KeyEntry } from "./linkBridge";

/** The commands `Workspace` runs; the `show_*` ones are the right panel's (`PanelTargets`). */
export type HeaderCommand = Exclude<
  CompanionCommand,
  "show_docs" | "show_prompt"
>;

/** What a refused handle says, in plain words for the phone. */
export interface Refusal {
  code: "surface_absent" | "internal" | "waiting_for_answer" | "bad_request";
  message: string;
}

/** Registered by `Workspace` for its own id. */
export interface WorkspaceTargets {
  /** Focus the CC terminal (left half). A no-op while the workspace is hidden. */
  focusTerminal(): void;
  /**
   * May a phone command move the Mac's REAL focus inside this workspace? `false` while the
   * operator's keyboard is outside it (the picker, Settings, another workspace) or in a dialog.
   * Every text or send command asks this first; it never decides where the phone's keys land.
   */
  mayTakeFocus(): boolean;
  /** Start the agent again in this workspace (its "Session ended" button). */
  relaunch(): void;
  /**
   * Run a header command through the button's own path. Resolves `null` once the command was
   * sent, or a refusal (the button is not shown here, or the session refused the injection).
   * `remote_session` has no button: it goes to Rust, which pushes the ID to the phone itself.
   */
  runCommand(command: HeaderCommand): Promise<Refusal | null>;
  /** `keys` for the terminal: the VT bytes into the CC session (WP4 Phase 2). */
  terminalKeys(keys: readonly KeyEntry[]): Promise<Refusal | null>;
  /**
   * Scroll the CC terminal by `lines` (negative = up): what the wheel does there (xterm's viewport
   * on a normal buffer; wheel ticks through the injection funnel for an alternate-screen TUI).
   * `null` only when something moved or was sent.
   */
  scrollTerminal(lines: number): Promise<Refusal | null>;
}

/**
 * Registered by `RightPanelHost` for its workspace once the Prompt panel's view exists (the panel
 * is lazy-loaded, so this can lag the workspace's own handle by one chunk load).
 */
export interface PanelTargets {
  /** Append to the Prompt draft through the panel's own write path, caret at the end. */
  deliverText(text: string): Refusal | null;
  /** `keys` for the Prompt: CM6 transactions (⏎ = newline, never send). */
  promptKeys(keys: readonly KeyEntry[]): Refusal | null;
  /** What ⌘↵ does in this Prompt panel. Resolves a refusal when nothing was (or could be) sent. */
  sendPrompt(): Promise<Refusal | null>;
  /**
   * Front the Prompt tab: what ⌘⇧O does, focusing its editor only when `takeFocus`. The tab is in
   * front when this returns, so keys the phone sends next find it there.
   */
  frontPrompt(takeFocus: boolean): void;
  /** Front the Docs tab: what ⌘⇧K does. Refused while this workspace has no Docs tab. */
  showDocs(): Refusal | null;
  /** Scroll the front right-panel tab by `lines`. */
  scrollRight(lines: number): Refusal | null;
}

/**
 * Registered by the open `ProjectPicker` (the full-screen one or the ⌘⇧N overlay's): its ONE
 * selection model (operator decision Q1), shared with the Mac keyboard's ↑/↓/⏎.
 */
export interface PickerTargets {
  /** Move the highlight; `false` when there are no rows. */
  move(delta: number): boolean;
  /** Open the highlighted row through the row's own click path; `false` with no rows. */
  enter(): boolean;
}

/** Registered by `PickerOverlay`: what Esc does on it. The full-screen picker has none. */
export interface PickerCancelTarget {
  cancel(): void;
}

/** Registered once by `App`. */
export interface AppTargets {
  /** Promote `id` to center stage through the ⌘⇧digit funnel. */
  promote(id: string): void;
  /**
   * Open the new-workspace picker (what ⌘⇧N does). `false` when no workspace is open: the
   * full-screen picker is already the whole window, so there is nothing to open.
   */
  openPicker(): boolean;
  /** Open a project at center stage: what the project picker hands App. */
  openProject: OpenHandler;
  /** The workflow gate for a listed project, as its picker row reads it. */
  rowGate: RowGate;
  /**
   * Close `id` as its × does, without the dialog. `false` = it has unsaved files, and it stays
   * open: nobody is at the Mac to be asked about them.
   */
  closeWorkspace(id: string): boolean;
  /** Every open workspace, with its live session (`null` while none runs). */
  openWorkspaces(): { id: string; path: string; sessionId: string | null }[];
  /** The center-stage workspace id, or `null` (the picker view). */
  centerStage(): string | null;
}

const workspaces = new Map<string, WorkspaceTargets>();
const panels = new Map<string, PanelTargets>();
let app: AppTargets | null = null;
let picker: PickerTargets | null = null;
let pickerCancel: PickerCancelTarget | null = null;

export function registerPickerTargets(t: PickerTargets): () => void {
  picker = t;
  return () => {
    if (picker === t) picker = null;
  };
}

export function pickerTargets(): PickerTargets | null {
  return picker;
}

export function registerPickerCancel(t: PickerCancelTarget): () => void {
  pickerCancel = t;
  return () => {
    if (pickerCancel === t) pickerCancel = null;
  };
}

export function pickerCancelTarget(): PickerCancelTarget | null {
  return pickerCancel;
}

/** Register `id`'s handle; the returned function unregisters it (only if still the same one). */
export function registerWorkspaceTargets(
  id: string,
  targets: WorkspaceTargets,
): () => void {
  workspaces.set(id, targets);
  return () => {
    if (workspaces.get(id) === targets) workspaces.delete(id);
  };
}

export function workspaceTargetsFor(id: string): WorkspaceTargets | undefined {
  return workspaces.get(id);
}

export function registerPanelTargets(
  id: string,
  targets: PanelTargets,
): () => void {
  panels.set(id, targets);
  return () => {
    if (panels.get(id) === targets) panels.delete(id);
  };
}

export function panelTargetsFor(id: string): PanelTargets | undefined {
  return panels.get(id);
}

export function registerAppTargets(targets: AppTargets): () => void {
  app = targets;
  return () => {
    if (app === targets) app = null;
  };
}

export function appTargets(): AppTargets | null {
  return app;
}

/** Tests only. */
export function resetCompanionTargetsForTests(): void {
  workspaces.clear();
  panels.clear();
  app = null;
  picker = null;
  pickerCancel = null;
}
