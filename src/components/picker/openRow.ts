// THE open path of a listed project: what a click on its row does. The picker and the paired phone
// (`src/companion/projects.ts`) both open through this file, so they cannot drift apart.
//
// Two steps, because a caller may have to stop between them (the picker asks about a live SSH
// session; the phone's time may be up): `planOpen` decides and changes nothing, `commitOpen`
// records the open and hands the project over.
//
// ⚠️ The action is **derived here, at open time**, from the announce map, never read back from a
// rendered label. M12 WP1 Verdict (b): *the announcement is a prediction, never the input to the
// action.* `.session.md` can vanish while the picker is open; deriving late makes a stale label
// harmless (nothing fires) instead of wrong (a restore whose pointer is gone).

import { invoke } from "@tauri-apps/api/core";
import { readAgent, type Agent } from "../../state/agentCaps";
import {
  hostFromOpenCheck,
  hostSubstrateFor,
  type HostSubstrate,
} from "../../state/hostSubstrate";
import type { AnnounceMap, AutoResumeAction } from "../../state/predictAction";
import { missingProfileRefusal, type Profile } from "../../state/profiles";
import { isWorkflowApplicable } from "../../state/workflowApplicable";
import {
  actionForIntent,
  rowAffordances,
  type OpenIntent,
} from "./announceRow";
import { mapIpcError } from "./ipcError";
import type { RecentProject } from "./ProjectPicker";
import {
  remoteOpenPlan,
  type RemoteAskKind,
  type RemoteOpenCheck,
  type RemoteStartSignals,
} from "./remoteRow";

/** Hand a project to App (`openWorkspace`). `intent` is NOT recoverable from `action`: see below. */
export type OpenHandler = (
  projectPath: string,
  action: AutoResumeAction,
  intent: OpenIntent,
  agent: Agent,
) => void;

/** The workflow gate's answer for one row; `start` = what a remote open check just observed. */
export type RowGate = (
  row: RecentProject | undefined,
  start: RemoteStartSignals | null,
) => boolean;

/**
 * The workflow funnel for a listed row. ⚠️ `gate` is the RAW app-wide gate: this is one of the
 * funnel's wrappers (`workflowApplicableGuard.test.ts`).
 *
 * M18 WP4: a remote START's host input is the substrate its check just observed, never the cached
 * map, which predates that check.
 */
export function isRowApplicable(
  gate: boolean,
  row: RecentProject | undefined,
  hosts: Readonly<Record<string, HostSubstrate>>,
  start: RemoteStartSignals | null,
): boolean {
  return isWorkflowApplicable(
    gate,
    row?.profile ?? null,
    start !== null
      ? hostFromOpenCheck(start)
      : hostSubstrateFor(row?.project_path ?? "", hosts),
    readAgent(row?.agent),
  );
}

/** What `commitOpen` needs. */
export interface OpenStep {
  action: AutoResumeAction;
  intent: OpenIntent;
  agent: Agent;
}

export type OpenPlan =
  | ({ kind: "open" } & OpenStep)
  /** A live SSH session Claudesk did not leave running (R-4): the caller decides what to do. */
  | { kind: "ask"; ask: RemoteAskKind; message: string; reconnect: OpenStep }
  /** Nothing opens. `offer` is the one thing that could help, if any. */
  | { kind: "refused"; message: string; offer: "remove" | "retry" | null };

/** Attach to a session that is already running: it fires nothing. */
function reconnectStep(agent: Agent): OpenStep {
  return { action: null, intent: "reconnect", agent };
}

/**
 * Decide what opening `projectPath` through the `intent` door does. Changes nothing and never
 * throws. `row` is its listed record (`undefined` = not listed: a plain local open).
 */
export async function planOpen(
  projectPath: string,
  row: RecentProject | undefined,
  intent: OpenIntent,
  from: { announce: AnnounceMap; profiles: Profile[]; rowGate: RowGate },
): Promise<OpenPlan> {
  // An unknown stored agent reads as Claude Code (M19 WP4, operator ruling).
  const agent = readAgent(row?.agent);
  let announce = from.announce;
  let start: RemoteStartSignals | null = null;
  let reconnect = false;
  // M17 WP3 — a REMOTE row is checked BEFORE anything is recorded: the row is re-validated, its
  // host link brought up, its folder confirmed. A failure leaves no empty workspace and no stamp.
  if (row?.remote != null) {
    let check: RemoteOpenCheck;
    try {
      check = await invoke<RemoteOpenCheck>("remote_open_check", {
        projectPath,
      });
    } catch (e) {
      return {
        kind: "refused",
        message: mapIpcError("open remote project", e),
        offer: null,
      };
    }
    const plan = remoteOpenPlan(projectPath, check);
    if (plan.open === null)
      return {
        kind: "refused",
        message: plan.message,
        offer: plan.offerRemove ? "remove" : plan.offerRetry ? "retry" : null,
      };
    if (plan.open === "ask")
      return {
        kind: "ask",
        ask: plan.kind,
        message: plan.message,
        reconnect: reconnectStep(agent),
      };
    // M17 WP5 (AC-3.3) — a remote START derives its action from the check's signals, never from
    // the map: its remote entry comes from the LOCAL record.
    if (plan.open === "reconnect") reconnect = true;
    else announce = plan.announce;
    if (check.kind === "start") start = check;
  }
  // F-b A.6 — a row naming an unlisted profile opens NOTHING. The backend would refuse the spawn
  // anyway; refusing here means no empty workspace is minted for it.
  const refusal = missingProfileRefusal(row?.profile, from.profiles);
  if (refusal !== null)
    return { kind: "refused", message: refusal, offer: null };
  if (reconnect) return { kind: "open", ...reconnectStep(agent) };
  const { action } = rowAffordances(
    projectPath,
    announce,
    from.rowGate(row, start),
  );
  // ⚠️ P4.6 — `intent` travels ALONGSIDE the action. `null` is ambiguous downstream (the no-fire
  // door, or the row door with no signal) and the backend gates the argv arm on the door itself.
  return {
    kind: "open",
    action: actionForIntent(action, intent),
    intent,
    agent,
  };
}

/**
 * Stamp recency, then open. Answers the message to show when recording failed; nothing opens then,
 * since the store is in an unknown state. Every door records the open; only the firing differs.
 */
export async function commitOpen(
  projectPath: string,
  step: OpenStep,
  onOpen: OpenHandler,
): Promise<string | null> {
  try {
    await invoke("record_open", { path: projectPath });
    onOpen(projectPath, step.action, step.intent, step.agent);
    return null;
  } catch (e) {
    return mapIpcError("open project", e);
  }
}
