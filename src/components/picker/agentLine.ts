// M19 WP4 Phase 2 — the picker cell's AGENT line, as a value (`arch/agent-clis.md` §G).
//
// Pure, so every rule is one assertion (`agentLine.test.ts`) rather than a render path a reader
// has to simulate — the `cellLines` precedent. `ProjectModelCell` renders what this returns and
// re-decides nothing.
//
// The rules (WP4 plan D2/D5, as revised at Phase 2 verify-human, 2026-12-02):
//  - A REMOTE row has no agent line: only a `remote`-capable agent may run there (arch §A).
//  - The line shows when more than one agent is offered (a usable `agy` is installed), or when
//    the row already runs a non-default agent (so it stays visible if that CLI disappears).
//  - It is editable only when the project is NOT open (D2: a respawn re-reads the row, so a
//    switch under an open workspace would run the other agent inside it) and more than one agent
//    is offered.
//  - ⚠️ Every offered agent is selectable, profile row or not (operator: "the agent pick will
//    determine the profile being offered"). Picking an agent without the `profiles` cap resets
//    the row's profile to the default in the same write (`config_store::set_project_agent`).
//  - The line is rendered FIRST in the cell: it decides which of the other lines exist.
//  - A switch that would LOSE something (a profile, a pending resume) asks first (below).

import {
  agentCaps,
  agentLabel,
  defaultAgent,
  offeredAgents,
  readAgent,
  type Agent,
  type AgentAvailability,
} from "../../state/agentCaps";
import { isDefaultProfile } from "../../state/workflowApplicable";
import type { ConfirmSpec } from "../workspace/editor/confirmDialog";

export const AGENT_LINE_PREFIX = "Agent: ";

export interface AgentOption {
  readonly agent: Agent;
  readonly label: string;
}

export type AgentLine =
  | { readonly kind: "none" }
  | {
      readonly kind: "line";
      readonly agent: Agent;
      readonly text: string;
      /** The row runs the absent-key agent (styled dim, like an unset value). */
      readonly isDefault: boolean;
      readonly editable: boolean;
      /** The `<select>`'s choices, in `AGENTS` order. */
      readonly options: readonly AgentOption[];
    };

export function agentLineFor(inputs: {
  stored: string | null | undefined;
  remote: boolean;
  /** The project's workspace is open (or opening). */
  open: boolean;
  availability: AgentAvailability;
}): AgentLine {
  if (inputs.remote) return { kind: "none" };
  const agent = readAgent(inputs.stored);
  const offered = offeredAgents(inputs.availability);
  const isDefault = agent === defaultAgent();
  if (offered.length < 2 && isDefault) return { kind: "none" };
  return {
    kind: "line",
    agent,
    text: `${AGENT_LINE_PREFIX}${agentLabel(agent)}`,
    isDefault,
    editable: !inputs.open && offered.length > 1,
    options: offered.map((a) => ({ agent: a, label: agentLabel(a) })),
  };
}

// ── M19 WP4 Phase 2 (P2.verify-human.7) — confirm an agent switch that LOSES something ─────────
//
// Operator, 2026-12-02: "if an action is going to delete something and can't be easily undone, a
// confirmation is needed always". A switch can lose two things, both irreversible from the UI:
//  - a non-default PROFILE, when the new agent has no `profiles` cap (the backend resets the row
//    to the default in the same write; switching back does not restore it);
//  - a pending RESUME (`↻ continue`): any agent change clears the row's unclean-exit flag, so the
//    next open starts fresh instead of resuming the crashed session.
// The model and drive mode are NOT lost: they stay stored and are only hidden for an agent
// without those caps. A switch that loses nothing asks nothing (no confirmation for its own sake).

export interface AgentSwitchContext {
  from: Agent;
  to: Agent;
  /** The row's profile reference (`null` = default). */
  profile: string | null;
  /** The row's announcement is the flag-based resume (`↻ continue`). */
  pendingResume: boolean;
}

/** What switching `from` → `to` would irreversibly lose, as phrases; `[]` = nothing. */
export function agentSwitchLosses(ctx: AgentSwitchContext): readonly string[] {
  if (ctx.from === ctx.to) return [];
  const losses: string[] = [];
  if (!agentCaps(ctx.to).profiles && !isDefaultProfile(ctx.profile)) {
    losses.push(
      `its profile "${(ctx.profile ?? "").trim()}" (the project goes back to the default profile)`,
    );
  }
  if (ctx.pendingResume) {
    losses.push(
      "its pending ↻ continue (the next open starts a fresh session instead of resuming)",
    );
  }
  return losses;
}

export type AgentSwitchChoice = "switch" | "cancel";

/** The confirmation for a lossy switch. Cancel is the focused default and what Esc means. */
export function agentSwitchSpec(
  projectLabel: string,
  to: Agent,
  losses: readonly string[],
): ConfirmSpec<AgentSwitchChoice> {
  return {
    title: `Switch ${projectLabel} to ${agentLabel(to)}?`,
    message: `This loses ${losses.join(", and ")}. It can't be undone.`,
    buttons: [
      { id: "cancel", label: "Cancel", value: "cancel", variant: "primary" },
      {
        id: "switch",
        label: `Switch to ${agentLabel(to)}`,
        value: "switch",
        variant: "danger",
      },
    ],
    escValue: "cancel",
  };
}
