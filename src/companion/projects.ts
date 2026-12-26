// The phone's projects (arch/companion-link.md §F → "Projects"): the listed ones and opening one,
// the places a new one may go, making one there or opening a folder that is there already, and
// answering what Claude Code asks as it starts.
//
// ⚠️ Rules this file keeps:
// - **The phone names things by id, never by path.** Ids come from `Handed`, good until the next
//   list or until it disconnects (`forgetHandedOutIds`). A path is sent for SHOWING only
//   (`~/Work/Tmp`; operator, 2026-12-26: two places can share a name).
// - **Every step works with nobody at the Mac** (operator, 2026-12-26). A failure is told in words
//   the phone can show, and never waits on something only the Mac can show.
// - **An accepted open or create owes exactly one outcome** (`companion_push`). Rust fails it by itself at
//   30 s, so this file gives up earlier (`OPEN_WITHIN_MS`) and starts nothing after that.
// - No name or path in a log line.

import { invoke } from "@tauri-apps/api/core";
import { addProject } from "../components/picker/addProjectIpc";
import { rowAffordances } from "../components/picker/announceRow";
import { commitOpen, planOpen } from "../components/picker/openRow";
import { orderPickerRows } from "../components/picker/pickerOrder";
import type { RecentProject } from "../components/picker/ProjectPicker";
import { readAgent } from "../state/agentCaps";
import type { AnnounceMap } from "../state/predictAction";
import { listProfiles } from "../state/profiles";
import { canonicalizeProjectPath, deriveDisplayName } from "../state/workspace";
import { shortHost } from "../state/workspaceSurfaces";
import {
  appTargets,
  workspaceTargetsFor,
  type AppTargets,
  type Refusal,
} from "./companionTargets";

/** Everything from accepting a request to a ready session. Under Rust's 30 s (`push_within`). */
export const OPEN_WITHIN_MS = 27_000;
const LOOK_EVERY_MS = 50;
/**
 * How long the part BEFORE the `result` may take. ⚠️ Rust answers `timeout` by itself at 5 s
 * (`reply_timeout`), so anything found out later than this must start nothing: a disk read can wait
 * behind a macOS permission prompt.
 */
const ACCEPT_WITHIN_MS = 4_500;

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
const projects = new Handed("project");
const folders = new Handed("folder");

/** The phone disconnected: what it was handed is void. */
export function forgetHandedOutIds(): void {
  roots.forget();
  projects.forget();
  folders.forget();
}

/** Rust's `PhoneProjects`. */
interface PhoneProjects {
  listed: { project: RecentProject; shown: string }[];
  roots: { path: string; shown: string }[];
}

const readProjects = () => invoke<PhoneProjects>("companion_projects");

/** What the picker announces per row. A failed read costs the announcements, never the list. */
async function readAnnouncements(): Promise<AnnounceMap> {
  try {
    return await invoke<AnnounceMap>("picker_announce_actions");
  } catch (e) {
    console.warn("companion link: picker_announce_actions failed", e);
    return {};
  }
}

/** The `projects` message. Rejects (with words for the phone) when the list cannot be read. */
export async function projectsMessage(): Promise<Record<string, unknown>> {
  const app = appTargets();
  const [read, announce] = await Promise.all([
    readProjects(),
    readAnnouncements(),
  ]);
  const shown = new Map(
    read.listed.map((l) => [l.project.project_path, l.shown]),
  );
  // The picker's own order: not open first, the open ones last.
  const { available, open } = orderPickerRows(
    read.listed.map((l) => l.project),
    app?.openWorkspaces().map((w) => w.path) ?? [],
  );
  const rows = [...available, ...open];
  const ids = projects.replace(rows.map((r) => r.project_path));
  return {
    type: "projects",
    items: rows.map((r, i) => {
      const isOpen = i >= available.length;
      // As on the row: an open project announces nothing, since opening it only switches to it.
      const note = isOpen
        ? null
        : rowAffordances(
            r.project_path,
            announce,
            app?.rowGate(r, null) ?? false,
          ).announcement;
      return {
        project_id: ids[i].id,
        name: r.display_name ?? deriveDisplayName(r.project_path),
        hint:
          r.remote != null
            ? `${shortHost(r.remote.host)}:${r.remote.path}`
            : shown.get(r.project_path),
        open: isOpen,
        remote: r.remote != null,
        ...(note !== null && { note }),
      };
    }),
    roots: roots
      .replace(read.roots.map((p) => p.path))
      .map(({ id, path }, i) => ({
        root_id: id,
        name: deriveDisplayName(path),
        path: read.roots[i].shown,
      })),
    truncated: false, // Rust cuts the lists to the line limit (`fit_line`)
  };
}

const STARTING: Refusal = {
  code: "internal",
  message: "Claudesk is still starting up.",
};
/** The phone was told `timeout` already, so this is not seen. */
const LATE: Refusal = {
  code: "internal",
  message: "That took too long, so nothing was opened.",
};
const tooLate = (asked: number) => Date.now() - asked > ACCEPT_WITHIN_MS;
const STALE: Refusal = {
  code: "surface_absent",
  message: "That list is out of date. Refresh it and try again.",
};

/**
 * `opened` alone = the session takes input. With `asks_*` it waits on a question only the operator
 * can answer (`answerStartup`).
 */
type Outcome =
  | {
      state: "opened";
      workspace_id: string;
      asks_trust?: true;
      asks_bypass?: true;
    }
  | { state: "failed"; message: string };

function failed(why: string): Outcome {
  return { state: "failed", message: why };
}

/** Send the ONE outcome an accepted request owes. */
function owe(token: number, work: Promise<Outcome>): void {
  void work
    .catch((e) => {
      console.warn("companion link: opening a project failed", e);
      return failed("Claudesk hit an error opening it.");
    })
    .then((body) => invoke("companion_push", { token, body }))
    .catch((e) => console.warn("companion link: companion_push failed", e));
}

/** Open a listed project. `null` = accepted: the outcome follows with `token`. */
export function openListedProject(id: string, token: number): Refusal | null {
  const app = appTargets();
  if (!app) return STARTING;
  const path = projects.path(id);
  if (path === undefined) return STALE;
  owe(token, openListed(app, path, Date.now() + OPEN_WITHIN_MS));
  return null;
}

/**
 * What a click on its picker row does, auto-resume included, through the same `openRow.ts`. One
 * already open only comes to center stage. Where the Mac would ask about a live SSH session, this
 * reconnects: that loses nothing, and nobody is at the Mac to answer.
 */
async function openListed(
  app: AppTargets,
  path: string,
  until: number,
): Promise<Outcome> {
  const already = workspaceOn(app, path);
  if (already) {
    app.promote(already.id);
    return whenReady(app, path, until);
  }
  // Read again, not kept from the list: the phone may have shown it for an hour.
  const [read, announce, profiles] = await Promise.all([
    readProjects(),
    readAnnouncements(),
    listProfiles(),
  ]);
  const row = read.listed.find((l) => l.project.project_path === path)?.project;
  if (!row)
    return failed(
      "That project is no longer in Claudesk's list, or its folder is gone.",
    );
  const plan = await planOpen(path, row, "fire", {
    announce,
    profiles,
    rowGate: app.rowGate,
  });
  if (plan.kind === "refused") return failed(plan.message);
  // An SSH check can outlast the phone's wait: it was told "failed", so nothing may open now.
  if (Date.now() >= until) return failed("It did not open in time.");
  const step = plan.kind === "ask" ? plan.reconnect : plan;
  const notRecorded = await commitOpen(path, step, app.openProject);
  if (notRecorded !== null) return failed(notRecorded);
  return whenReady(app, path, until);
}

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
  if (!app) return STARTING;
  const root = roots.path(rootId);
  if (root === undefined) return STALE;
  const asked = Date.now();
  let path: string;
  try {
    path = await invoke<string>("companion_create_folder", { root, name });
  } catch (e) {
    return { code: "bad_request", message: String(e) };
  }
  if (tooLate(asked)) return LATE;
  // Its trust question is answered Yes: the operator made this folder by asking for it, and it is
  // empty.
  owe(
    token,
    openAdded(
      app,
      path,
      asked + OPEN_WITHIN_MS,
      "The folder was made, but Claudesk could not add it.",
      { yes: { trust: true }, also: KEPT },
    ),
  );
  return null;
}

/** Said after every reason: the folder is there, so a second create would be refused. */
const KEPT = " The folder was made and is in your project list.";

/**
 * Add `path` and open it as Open Folder does: no auto-resume. `also` ends every failure after the
 * add.
 */
async function openAdded(
  app: AppTargets,
  path: string,
  until: number,
  notAdded: string,
  then: { yes?: Yes; also?: string } = {},
): Promise<Outcome> {
  let agent;
  try {
    agent = readAgent((await addProject(path)).agent);
  } catch (e) {
    console.warn("companion link: adding a project failed", e);
    return failed(notAdded);
  }
  app.openProject(path, null, "no-fire", agent);
  return whenReady(app, path, until, then);
}

/** The `folders` message for a place: what is in it and not in the project list. */
export async function foldersMessage(
  rootId: string,
): Promise<{ push: Record<string, unknown> } | { refused: Refusal }> {
  const root = roots.path(rootId);
  if (root === undefined) return { refused: STALE };
  let paths: string[];
  try {
    paths = await invoke<string[]>("companion_list_folders", { root });
  } catch (e) {
    return { refused: { code: "surface_absent", message: String(e) } };
  }
  const push = {
    type: "folders",
    root_id: rootId,
    items: folders.replace(paths).map(({ id, path }) => ({
      folder_id: id,
      name: deriveDisplayName(path),
    })),
    truncated: false,
  };
  return { push };
}

/** Add a folder that is there already and open it. `null` = accepted: the outcome follows. */
export async function openFolder(
  id: string,
  token: number,
): Promise<Refusal | null> {
  const app = appTargets();
  if (!app) return STARTING;
  const path = folders.path(id);
  if (path === undefined) return STALE;
  const asked = Date.now();
  // Asked again: it may be gone, or have been added on the Mac since.
  const root = path.slice(0, path.lastIndexOf("/")) || "/";
  let now: string[];
  try {
    now = await invoke<string[]>("companion_list_folders", { root });
  } catch (e) {
    return { code: "surface_absent", message: String(e) };
  }
  if (!now.includes(path)) return STALE;
  if (tooLate(asked)) return LATE;
  owe(
    token,
    openAdded(
      app,
      path,
      asked + OPEN_WITHIN_MS,
      "Claudesk could not add that folder.",
    ),
  );
  return null;
}

const NOT_ASKED: Refusal = {
  code: "surface_absent",
  message: "Claude Code is not asking that there.",
};

const UNSAVED: Refusal = {
  code: "surface_absent",
  message: "That workspace has unsaved files on the Mac, so it was left open.",
};
/** A request that owes a push came without its token. */
export const UNROUTED: Refusal = {
  code: "internal",
  message: "Claudesk could not route that request.",
};

/** Workspaces a question is being answered in. ⚠️ Two at once could answer the NEXT question. */
const answering = new Set<string>();

/**
 * The operator's answer to a question a `project_open` said is up. Yes: typed there, and `null` =
 * accepted, one more `project_open` follows with `token`. No: the workspace closes, so no stuck one
 * is left. Refused, with nothing typed, unless that very question is up now.
 */
export async function answerStartup(
  workspaceId: string,
  question: "trust" | "bypass",
  yes: boolean,
  token: number | undefined,
): Promise<Refusal | null> {
  const app = appTargets();
  if (!app) return STARTING;
  const ws = app.openWorkspaces().find((w) => w.id === workspaceId);
  if (!ws || ws.sessionId === null || answering.has(workspaceId))
    return NOT_ASKED;
  answering.add(workspaceId); // before the first await: a second answer must not pass here too
  const done = () => answering.delete(workspaceId);
  const asked = Date.now();
  let accepted = false;
  try {
    const now = await lookAt(ws.sessionId, ws.path, {}, 0);
    if (now !== `asks_${question}`) return NOT_ASKED;
    if (tooLate(asked)) return LATE;
    if (!yes) return app.closeWorkspace(workspaceId) ? null : UNSAVED;
    if (token === undefined) return UNROUTED;
    const until = asked + OPEN_WITHIN_MS;
    const answered = { [question]: true };
    owe(token, whenReady(app, ws.path, until, { yes: answered }).finally(done));
    accepted = true;
    return null;
  } finally {
    if (!accepted) done();
  }
}

/** The startup questions to answer Yes. ⚠️ Only what the operator said, or implied by creating. */
type Yes = { trust?: true; bypass?: true };

/** Rust's one watcher (`startup.rs`). `withinMs` 0 = one look. */
function lookAt(
  sessionId: string,
  projectPath: string,
  yes: Yes,
  withinMs: number,
): Promise<Startup> {
  return invoke<Startup>("companion_await_ready", {
    sessionId,
    projectPath,
    yes: { trust: yes.trust ?? false, bypass: yes.bypass ?? false },
    withinMs,
  });
}

/**
 * Wait until the session on `path` takes input, or asks something `yes` does not answer. One that
 * ends as it starts is started once more: both questions default to "No, exit".
 */
async function whenReady(
  app: AppTargets,
  path: string,
  until: number,
  { yes = {}, also = "" }: { yes?: Yes; also?: string } = {},
): Promise<Outcome> {
  let before: string | null = null;
  for (let round = 0; round < 2; round++) {
    const ws = await runningSession(app, path, before, until);
    if (ws === null) return failed(`The session did not start there.${also}`);
    const types = yes.trust === true || yes.bypass === true;
    if (types) answering.add(ws.id);
    let startup: Startup;
    try {
      startup = await lookAt(
        ws.sessionId,
        path,
        yes,
        Math.max(0, until - Date.now()),
      );
    } finally {
      if (types) answering.delete(ws.id);
    }
    const opened = { state: "opened", workspace_id: ws.id } as const;
    switch (startup) {
      case "ready":
        return opened;
      case "asks_trust":
        return { ...opened, asks_trust: true };
      case "asks_bypass":
        return { ...opened, asks_bypass: true };
      case "exited":
        before = ws.sessionId;
        if (round === 0) workspaceTargetsFor(ws.id)?.relaunch();
        continue;
      case "timed_out":
        return failed(`The session did not get ready in time.${also}`);
    }
  }
  return failed(`The session ended as it started.${also}`);
}

function workspaceOn(app: AppTargets, path: string) {
  const key = canonicalizeProjectPath(path);
  return app
    .openWorkspaces()
    .find((w) => canonicalizeProjectPath(w.path) === key);
}

/** The workspace open on `path` once it has a session other than `before`; `null` after `until`. */
async function runningSession(
  app: AppTargets,
  path: string,
  before: string | null,
  until: number,
): Promise<{ id: string; sessionId: string } | null> {
  for (;;) {
    const ws = workspaceOn(app, path);
    if (ws && ws.sessionId !== null && ws.sessionId !== before)
      return { id: ws.id, sessionId: ws.sessionId };
    if (Date.now() >= until) return null;
    await new Promise((r) => setTimeout(r, LOOK_EVERY_MS));
  }
}
