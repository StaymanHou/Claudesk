// M21 WP3 — what each open workspace tells the companion link about itself (arch §F).
//
// Three facts per workspace id, all written BY the workspace (the only place they are known):
//
// - `commands`: the subset of `clear` / `session_restore` / `show_docs` / `show_prompt` /
//   `remote_session` it offers RIGHT NOW (`show_prompt` always: every workspace has a Prompt tab;
//   `remote_session` has no control on the Mac: a local CC session that is running), plus
//   `product_vision` / `session_start` wherever the skill row shows (the first is phone-only).
//   Written by `Workspace.tsx` from the very booleans that decide whether the two header buttons
//   and the Docs tab render (`showClearButton`, `showSkillButtons`, the workflow funnel), so the
//   phone's keys and the Mac cannot disagree.
//   ⚠️ Never recomputed elsewhere: the restore button depends on four per-workspace inputs (the
//   gate, the profile, the host substrate, the agent), only the workspace holds them.
// - the FOCUS RECORD (`record`, "terminal" | "prompt", default "terminal"): where keys for this
//   workspace land, written by real focus through Workspace's capture-phase focusin handler (the
//   one that feeds `deriveFocusHalf`). WP4's `focus_workspace` / `deliver_text` write it too.
//   ⚠️ Never derived from `document.activeElement`: there is ONE global focus and background
//   workspaces are `inert`, so it cannot answer for a background workspace.
//   `current` additionally says "other" while a non-terminal, non-Prompt surface (editor, diff,
//   the right-panel terminal) holds real focus; `focus.panel` reports it for the center stage.
// - `rightTab`: the right tab in front, written by `RightPanelHost` from the panel it RENDERS.
//   `focus.right_tab` reports it for the center stage, and `keys {panel: "right"}` is refused by
//   it, so what the phone was told and what it is refused cannot disagree.
//
// A workspace's entry is dropped when it closes (Workspace unmounts; all workspaces otherwise stay
// mounted). A tiny external store: the app-level publisher subscribes; React reads nothing here.

export type CompanionCommand =
  | "clear"
  | "session_restore"
  | "show_docs"
  | "show_prompt"
  | "remote_session"
  | "product_vision"
  | "session_start";
export type FocusRecord = "terminal" | "prompt";
export type FocusSurface = FocusRecord | "other";
/**
 * `focus.right_tab` on the wire. `RightPanel` must stay assignable to it, so a new panel is a
 * compile error until someone decides what the phone is told (`other` is there for that).
 */
export type RightTab =
  | "prompt"
  | "docs"
  | "editor"
  | "diff"
  | "terminal"
  | "other";

interface Entry {
  commands: CompanionCommand[];
  record: FocusRecord;
  current: FocusSurface;
  /** Unset until the right half has rendered once. */
  rightTab?: RightTab;
}

const entries = new Map<string, Entry>();
const listeners = new Set<() => void>();
let version = 0;

function changed() {
  version += 1;
  for (const l of listeners) l();
}

function entry(id: string): Entry {
  let e = entries.get(id);
  if (!e) {
    e = { commands: [], record: "terminal", current: "terminal" };
    entries.set(id, e);
  }
  return e;
}

/** The phone-facing command list from the workspace's own render decisions. Pure. */
export function companionCommands(shown: {
  clear: boolean;
  restore: boolean;
  docs: boolean;
  remoteSession: boolean;
  /** The workflow skill row is shown (the same condition as `restore`). */
  startWork: boolean;
}): CompanionCommand[] {
  const out: CompanionCommand[] = [];
  if (shown.clear) out.push("clear");
  if (shown.restore) out.push("session_restore");
  if (shown.docs) out.push("show_docs");
  out.push("show_prompt");
  if (shown.remoteSession) out.push("remote_session");
  if (shown.startWork) out.push("product_vision", "session_start");
  return out;
}

export function setWorkspaceCommands(
  id: string,
  commands: CompanionCommand[],
): void {
  const e = entry(id);
  if (e.commands.join() === commands.join()) return;
  e.commands = commands;
  changed();
}

/** Real focus landed on `surface` inside workspace `id` (or the link moved it, WP4). */
export function noteFocus(id: string, surface: FocusSurface): void {
  const e = entry(id);
  const record = surface === "other" ? e.record : surface;
  if (e.current === surface && e.record === record) return;
  e.current = surface;
  e.record = record;
  changed();
}

/** `tab` is the right tab in front in workspace `id`. */
export function setRightTab(id: string, tab: RightTab): void {
  const e = entry(id);
  if (e.rightTab === tab) return;
  e.rightTab = tab;
  changed();
}

/** The right tab in front in `id` (`undefined` before its right half rendered). */
export function rightTabFor(id: string): RightTab | undefined {
  return entries.get(id)?.rightTab;
}

/** The workspace closed. */
export function dropWorkspace(id: string): void {
  if (entries.delete(id)) changed();
}

export function commandsFor(id: string): CompanionCommand[] {
  return entries.get(id)?.commands ?? [];
}

/** Where keys for `id` land (default "terminal"). */
export function focusRecordFor(id: string): FocusRecord {
  return entries.get(id)?.record ?? "terminal";
}

/** The surface holding real focus in `id` (default "terminal"). */
export function focusSurfaceFor(id: string): FocusSurface {
  return entries.get(id)?.current ?? "terminal";
}

export function subscribeCompanionStore(l: () => void): () => void {
  listeners.add(l);
  return () => listeners.delete(l);
}

export function companionStoreVersion(): number {
  return version;
}

/** Tests only: forget every workspace. */
export function resetCompanionStoreForTests(): void {
  entries.clear();
  changed();
}

/**
 * Which surface a focus target is in, for the focus record. Pure (duck-typed `closest`, like
 * `deriveFocusHalf`): the Prompt panel's EDITOR (its CM6 `.cm-editor`) → "prompt"; anywhere in
 * the left half (the CC terminal) → "terminal"; anything else inside the workspace (incl. the
 * Prompt panel's own buttons, whose keys WP4 must not send into CM6) → "other".
 */
export function companionSurfaceFor(target: EventTarget | null): FocusSurface {
  if (!target || typeof (target as Element).closest !== "function")
    return "other";
  const el = target as Element;
  if (el.closest(".prompt-panel .cm-editor")) return "prompt";
  if (el.closest(".workspace-left")) return "terminal";
  return "other";
}
