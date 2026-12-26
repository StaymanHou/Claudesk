// The phone's projects (arch/companion-link.md §F → "Projects"): the places a new one may go, and
// making one there.
//
// ⚠️ Rules this file keeps:
// - **The phone names things by id, never by path.** Ids come from `Handed`, good until the next
//   list or until it disconnects (`forgetHandedOutIds`). A place's path is sent for SHOWING only
//   (`~/Work/Tmp`; operator, 2026-12-26: two places can share a name).
// - **Every step works with nobody at the Mac** (operator, 2026-12-26). A failure is told in words
//   the phone can show, and never waits on something only the Mac can show.
// - **An accepted create owes exactly one outcome** (`companion_push`). Rust fails it by itself at
//   30 s, so this file gives up earlier (`OPEN_WITHIN_MS`) and starts nothing after that.
// - No name or path in a log line.

import { invoke } from "@tauri-apps/api/core";
import { addProject } from "../components/picker/addProjectIpc";
import { readAgent } from "../state/agentCaps";
import { canonicalizeProjectPath, deriveDisplayName } from "../state/workspace";
import {
  appTargets,
  workspaceTargetsFor,
  type AppTargets,
  type Refusal,
} from "./companionTargets";

/** Everything from accepting a create to a ready session. Under Rust's 30 s (`push_within`). */
export const OPEN_WITHIN_MS = 27_000;
const LOOK_EVERY_MS = 50;

/** Rust's `startup::Startup`. */
type Startup = "ready" | "asks_trust" | "asks_bypass" | "exited" | "timed_out";

/** The ids handed to the phone for one kind of thing. A new list replaces them all. */
class Handed {
  private paths = new Map<string, string>();
  private lists = 0;
  constructor(private readonly prefix: string) {}

  replace(paths: readonly string[]): { id: string; path: string }[] {
    this.lists += 1;
    this.paths.clear();
    return paths.map((path, i) => {
      const id = `${this.prefix}-${this.lists}-${i}`;
      this.paths.set(id, path);
      return { id, path };
    });
  }

  path(id: string): string | undefined {
    return this.paths.get(id);
  }

  forget(): void {
    this.paths.clear();
  }
}

const roots = new Handed("root");

/** The phone disconnected: what it was handed is void. */
export function forgetHandedOutIds(): void {
  roots.forget();
}

/** The `projects` message. Rejects (with words for the phone) when the list cannot be read. */
export async function projectsMessage(): Promise<Record<string, unknown>> {
  const places = await invoke<{ path: string; shown: string }[]>(
    "companion_project_roots",
  );
  return {
    type: "projects",
    items: [],
    roots: roots.replace(places.map((p) => p.path)).map(({ id, path }, i) => ({
      root_id: id,
      name: deriveDisplayName(path),
      path: places[i].shown,
    })),
    truncated: false,
  };
}

const STALE_ROOT: Refusal = {
  code: "surface_absent",
  message: "That list is out of date. Refresh it and try again.",
};

/**
 * Make `name` in the place `rootId` and open it. `null` = accepted: the outcome follows through
 * `companion_push` with `token`. A refusal made nothing.
 */
export async function createProject(
  rootId: string,
  name: string,
  token: number,
): Promise<Refusal | null> {
  const app = appTargets();
  if (!app)
    return { code: "internal", message: "Claudesk is still starting up." };
  const root = roots.path(rootId);
  if (root === undefined) return STALE_ROOT;
  const until = Date.now() + OPEN_WITHIN_MS;
  let path: string;
  try {
    path = await invoke<string>("companion_create_folder", { root, name });
  } catch (e) {
    return { code: "bad_request", message: String(e) };
  }
  void openCreated(app, path, until)
    .catch((e) => {
      console.warn("companion link: opening a created project failed", e);
      return failed("Claudesk hit an error opening it.");
    })
    .then((body) => invoke("companion_push", { token, body }))
    .catch((e) => console.warn("companion link: companion_push failed", e));
  return null;
}

type Outcome =
  | { state: "opened"; workspace_id: string }
  | { state: "failed"; message: string };

function failed(why: string): Outcome {
  return { state: "failed", message: why };
}

/** Said after every reason: the folder is there, so a second create would be refused. */
const KEPT = "The folder was made and is in your project list.";

/**
 * Add the folder this request just made, open it as Open Folder does (no auto-resume), and wait
 * until Claude Code takes input. The trust question is answered with Yes: the operator made this
 * folder by asking for it, and it is empty.
 */
async function openCreated(
  app: AppTargets,
  path: string,
  until: number,
): Promise<Outcome> {
  let agent;
  try {
    agent = readAgent((await addProject(path)).agent);
  } catch (e) {
    console.warn("companion link: adding a created project failed", e);
    return failed("The folder was made, but Claudesk could not add it.");
  }
  app.openProject(path, agent);

  let before: string | null = null;
  // The second round only after the session ended: the question's default is "No, exit".
  for (let round = 0; round < 2; round++) {
    const ws = await runningSession(app, path, before, until);
    if (ws === null) return failed(`Claude Code did not start there. ${KEPT}`);
    const startup = await invoke<Startup>("companion_await_ready", {
      sessionId: ws.sessionId,
      projectPath: path,
      answerTrust: true,
      withinMs: Math.max(0, until - Date.now()),
    });
    switch (startup) {
      case "ready":
        return { state: "opened", workspace_id: ws.id };
      case "exited":
        before = ws.sessionId;
        if (round === 0) workspaceTargetsFor(ws.id)?.relaunch();
        continue;
      case "asks_bypass":
        return failed(
          `Claude Code is asking to accept its Bypass Permissions warning. ${KEPT}`,
        );
      case "asks_trust":
      case "timed_out":
        return failed(`Claude Code did not get ready in time. ${KEPT}`);
    }
  }
  return failed(`Claude Code ended as it started. ${KEPT}`);
}

/** The workspace open on `path` once it has a session other than `before`; `null` after `until`. */
async function runningSession(
  app: AppTargets,
  path: string,
  before: string | null,
  until: number,
): Promise<{ id: string; sessionId: string } | null> {
  const key = canonicalizeProjectPath(path);
  for (;;) {
    const ws = app
      .openWorkspaces()
      .find((w) => canonicalizeProjectPath(w.path) === key);
    if (ws && ws.sessionId !== null && ws.sessionId !== before)
      return { id: ws.id, sessionId: ws.sessionId };
    if (Date.now() >= until) return null;
    await new Promise((r) => setTimeout(r, LOOK_EVERY_MS));
  }
}
