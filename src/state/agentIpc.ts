// M19 WP4 Phase 2 — the agent axis's two IPC calls. No agent is NAMED here (the funnel guard):
// the payload is keyed by wire values and folded through `AGENTS`.

import { invoke } from "@tauri-apps/api/core";
import {
  AGENTS,
  defaultAgent,
  type Agent,
  type AgentAvailability,
} from "./agentCaps";

/**
 * Set a project's agent (Rust `project_set_agent`). Takes effect on the project's NEXT spawn; a
 * change clears the row's unclean-exit flag backend-side (the previous agent's session).
 * Refused for a remote row whose agent lacks the `remote` cap. On a non-default-profile row an
 * agent without the `profiles` cap is NOT refused: the row is reset to the default profile in
 * the same write (M19 WP4 operator ruling: the agent is the root choice).
 */
export async function setProjectAgent(
  projectPath: string,
  stored: string | null,
): Promise<void> {
  // Takes the STORED form (`toStored`; `null` = the absent-key agent), the value the cell
  // keeps, and sends the wire value the command parses. The store writes the default agent
  // back as an absent key.
  return invoke<void>("project_set_agent", {
    path: projectPath,
    agent: stored ?? defaultAgent(),
  });
}

/**
 * Which agents' CLIs are usable (Rust `agent_availability`): resolved once per app run, read once
 * per picker mount. Keys the backend sends for an agent this build does not know are dropped.
 */
export async function getAgentAvailability(): Promise<AgentAvailability> {
  const wire = await invoke<Record<string, boolean>>("agent_availability");
  const out: Partial<Record<Agent, boolean>> = {};
  for (const a of AGENTS) if (wire[a] === true) out[a] = true;
  return out;
}
