// M20 WP1 — the typed wrapper for `add_project` (Rust `config_store::commands::add_project`).
//
// ## `initial`: the new-project sheet's one atomic insert (`arch/session-resumption.md` §S.2)
// The sheet (M20 WP2) holds its choices as a DRAFT and writes them ONCE, here, together with
// the insert. The backend applies `initial` ONLY when the row is new: on a path that is already
// listed it is ignored and the row is only touched, because the picker's "is it listed?" is read
// from a possibly stale `recents`. ⚠️ Never stand this in with `add_project` + the per-field
// setters: a failure halfway would leave a row with some defaults and some choices.
//
// Each value is the WIRE form the matching per-field setter takes, and the backend normalizes it
// the same way (blank or `"default"` profile → absent, blank model → absent, Claude → absent
// key). Send `null` for a line the sheet does not show; never a value held from before a switch.

import { invoke } from "@tauri-apps/api/core";
import type { DriveMode } from "../../cc/driveMode";
import type { RecentProject } from "./ProjectPicker";

/** Rust `config_store::InitialSettings` (camelCase on the wire). */
export interface InitialSettings {
  /** The agent's wire value; `null` = Claude Code. */
  agent: string | null;
  profile: string | null;
  model: string | null;
  driveMode: DriveMode | null;
}

/**
 * Add `path` to the project list, or refresh its recency if it is already listed. Returns the
 * persisted record. `initial` (M20) is applied only when the row is inserted.
 */
export async function addProject(
  path: string,
  initial?: InitialSettings,
): Promise<RecentProject> {
  return invoke<RecentProject>("add_project", {
    path,
    initial: initial ?? null,
  });
}
