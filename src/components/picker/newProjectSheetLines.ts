// M20 WP2 — the new-project sheet's lines, as a value (`arch/session-resumption.md` §S.3).
//
// Picking an UNLISTED folder in Open Folder… shows a sheet with the row's spawn-time settings
// before the first spawn. This module says which lines that sheet has and what each offers; the
// component (`NewProjectSheet.tsx`) renders what this returns and re-decides nothing (the
// `cellLines` / `agentLineFor` precedent: every rule is one assertion, not a render path).
//
// ⚠️ THE LINES COME ONLY FROM THE ROW'S OWN FUNNELS, so the sheet and the row it creates cannot
// disagree on what a project gets:
//  - agent: `agentLineFor` (absent when only Claude Code is available, exactly like a row);
//  - profile / model: `agentCaps(agent)` (`profiles` / `modelOverride`);
//  - drive mode: the funnel `isWorkflowApplicable(gate, profile, host, agent)`, handed in as
//    `ctx.workflowApplicable` and asked with the DRAFT's profile and agent. ⚠️ It is a callback,
//    not the raw gate, for the reason `cellLines` takes the funnel's output: the picker builds it
//    (`gateOn` read only as the funnel's first argument, the host from `hostSubstrateFor`, the
//    agent through `readAgent`), so `workflowApplicableGuard.test.ts` sees every input come from
//    its seam. The derivation re-asks it per draft because a profile or agent switch changes it.
// ⚠️ Agent FIRST: it decides which of the other lines exist
// (`[PRIOR: a-choice-that-decides-relevance-leads-and-resets-its-dependents]`).
//
// ⚠️ THE SHEET SENDS ONLY WHAT IT SHOWS. A line the draft hides goes to the backend as `null`,
// never as a value typed before the switch that hid it: the insert REFUSES `agy` + a profile
// rather than resetting it (`config_store::InitialSettings`). And a change that hides a line
// clears that line in the draft too, asking nothing: nothing is stored before Open, so
// `[PRIOR: confirm-before-an-irreversible-loss]` does not fire.
//
// The drive-mode line is a gated surface: arm 4 of `offInvariantGuard.test.ts` polices this
// function as its `"4 ROW-CELL/newProjectSheetLines"` subject (§S.4).

import {
  agentCaps,
  readAgent,
  type AgentAvailability,
} from "../../state/agentCaps";
import type { Profile } from "../../state/profiles";
import { normalizeModelValue } from "../../cc/modelOverride";
import type { DriveMode } from "../../cc/driveMode";
import { agentLineFor, type AgentOption } from "./agentLine";
import type { InitialSettings } from "./addProjectIpc";

/** What the operator has chosen so far. Held in React state; NOTHING is persisted before Open. */
export interface SheetDraft {
  /**
   * The agent in its STORED form, as a row holds it (`toStored`: Claude Code = `null`, the
   * absent key). Read through `readAgent`, like a row's.
   */
  readonly agent: string | null;
  /** A listed profile's name; `null` = the default profile. */
  readonly profile: string | null;
  /** The model field's raw text (normalized only when sent). */
  readonly model: string;
  /** `null` = unset ("None (skills will ask)"). */
  readonly driveMode: DriveMode | null;
}

/** The picker's once-per-mount reads the lines are derived from. No new IPC per sheet. */
export interface SheetContext {
  readonly availability: AgentAvailability;
  /** The listed profiles (`profiles_list`); the default profile is not in it. */
  readonly profiles: readonly Profile[];
  /**
   * The workflow funnel for this folder, asked with a draft's profile and stored agent. The
   * picker binds the gate and the folder's host into it (see the header).
   */
  readonly workflowApplicable: (
    profile: string | null,
    agent: string | null,
  ) => boolean;
}

export type SheetLineKind = "agent" | "profile" | "model" | "driveMode";

export interface SheetLines {
  /** The lines that exist, in render order (agent first). */
  readonly order: readonly SheetLineKind[];
  /** The agent `<select>`'s choices; empty when there is no agent line. */
  readonly agentOptions: readonly AgentOption[];
  /** The profile `<select>`'s listed names (the default is offered separately). */
  readonly profileNames: readonly string[];
}

/** A fresh row's values: what Enter on an untouched sheet writes (= today's Open Folder…). */
export function freshSheetDraft(): SheetDraft {
  return { agent: null, profile: null, model: "", driveMode: null };
}

/** Which lines the sheet has for `draft`, and what each offers. Pure. */
export function newProjectSheetLines(
  draft: SheetDraft,
  ctx: SheetContext,
): SheetLines {
  const agentLine = agentLineFor({
    stored: draft.agent,
    remote: false,
    open: false,
    availability: ctx.availability,
  });
  const caps = agentCaps(readAgent(draft.agent));
  const order: SheetLineKind[] = [];
  if (agentLine.kind === "line") order.push("agent");
  if (caps.profiles) order.push("profile");
  if (caps.modelOverride) order.push("model");
  if (ctx.workflowApplicable(draft.profile, draft.agent)) {
    order.push("driveMode");
  }
  return {
    order,
    agentOptions: agentLine.kind === "line" ? agentLine.options : [],
    profileNames: caps.profiles ? ctx.profiles.map((p) => p.name) : [],
  };
}

/**
 * Apply one edit to the draft, then clear every value whose line the edited draft no longer
 * shows (an `agy` switch clears profile, model and drive mode; a non-default profile clears the
 * drive mode). No confirmation: nothing is stored yet.
 */
export function applySheetChange(
  draft: SheetDraft,
  change: Partial<SheetDraft>,
  ctx: SheetContext,
): SheetDraft {
  const next: SheetDraft = { ...draft, ...change };
  const shown = new Set(newProjectSheetLines(next, ctx).order);
  return {
    agent: next.agent,
    profile: shown.has("profile") ? next.profile : null,
    model: shown.has("model") ? next.model : "",
    driveMode: shown.has("driveMode") ? next.driveMode : null,
  };
}

/**
 * The `add_project` payload: each shown line's value in its wire form, `null` for every hidden
 * line. The agent is always sent in its stored form (Claude Code = `null`), even when the
 * agent line is absent: only Claude Code can be the draft's agent then.
 */
export function sheetToInitial(
  draft: SheetDraft,
  lines: SheetLines,
): InitialSettings {
  const shown = new Set(lines.order);
  return {
    agent: draft.agent,
    profile: shown.has("profile") ? draft.profile : null,
    model: shown.has("model") ? normalizeModelValue(draft.model) : null,
    driveMode: shown.has("driveMode") ? draft.driveMode : null,
  };
}

/**
 * The folder's name for the sheet's title: its last path component, which is what the row will
 * show (Rust `derive_display_name` takes `file_name()`). The whole path if it has none.
 */
export function sheetFolderName(path: string): string {
  return (
    path
      .split("/")
      .filter((s) => s !== "")
      .pop() ?? path
  );
}
