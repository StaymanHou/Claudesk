// M21 WP4 — the webview half of the companion link's request bridge (arch §F).
//
// Rust validates every phone command (sizes, names, the clamp) and emits the normalised request
// as `companion-request { req_id, request }` to this window; `answerRequest` acts on it through
// the handles in `companionTargets.ts` and the answer goes back with `companion_reply`. Rust
// waits 5 s, then answers `timeout` itself.
//
// ⚠️ Rules this file keeps:
// - **No requestAnimationFrame, and real focus never decides where keys land.** A hidden window
//   gets no rAF, and a background workspace is `inert`; the phone drives both (WP1 1.4: events,
//   CM6 and `invoke` work hidden and with the screen locked). Real focus is read for ONE question,
//   `mayTakeFocus`: may this command move it, or is the operator typing in the picker or a dialog?
// - **Every command calls the function its Claudesk control calls**, via the owner's handle.
// - **Never silent.** Every path answers, and a refusal carries plain words
//   (`[PRIOR: a-silent-non-action-must-not-read-as-done]`). A throw is `internal`.
// - **No request text in any log line** (a delivered text is the operator's dictation).
//
// Mounted ONCE, in App (`useLinkBridge`).

import { invoke } from "@tauri-apps/api/core";
import { useTauriListen } from "../useTauriListen";
import {
  focusRecordFor,
  rightTabFor,
  noteFocus,
  type CompanionCommand,
} from "./companionStore";
import {
  appTargets,
  panelTargetsFor,
  pickerCancelTarget,
  pickerTargets,
  workspaceTargetsFor,
  type Refusal,
} from "./companionTargets";

import { LINK_STATE_EVENT, type LinkStateView } from "./linkState";
import {
  answerStartup,
  createProject,
  foldersMessage,
  forgetHandedOutIds,
  openFolder,
  openListedProject,
  projectsMessage,
} from "./projects";

export const REQUEST_EVENT = "companion-request";

export type KeyEntry = { key: string } | { text: string };

/** The normalised request Rust forwards (the Rust `Request` enum, serialised). */
export type LinkRequest =
  | { type: "focus_workspace"; workspace_id: string }
  | { type: "deliver_text"; workspace_id: string; text: string }
  | { type: "send_prompt"; workspace_id: string }
  | {
      type: "run_command";
      workspace_id: string;
      command: CompanionCommand;
    }
  | {
      type: "scroll";
      workspace_id: string;
      panel: "left" | "right";
      lines: number;
    }
  | {
      type: "keys";
      workspace_id: string;
      /** Absent: the focus record decides. */
      panel?: "left" | "right";
      keys: KeyEntry[];
    }
  | { type: "list_projects" }
  | { type: "open_project"; project_id: string }
  | { type: "list_folders"; root_id: string }
  | { type: "open_folder"; folder_id: string }
  | { type: "answer_trust"; workspace_id: string; trust: boolean }
  | { type: "answer_bypass"; workspace_id: string; accept: boolean }
  | { type: "create_folder"; root_id: string; name: string }
  | { type: "new_workspace" }
  | { type: "picker"; action: "up" | "down" | "enter" | "cancel" };

export type ErrorCodeWire =
  | "unknown_workspace"
  | "surface_absent"
  | "bad_request"
  | "waiting_for_answer"
  | "internal";

export interface LinkReply {
  ok: boolean;
  error?: { code: ErrorCodeWire; message: string };
  /** A message Rust sends the phone right after this ok (it adds the phone's `req_id`). */
  push?: Record<string, unknown>;
}

const OK: LinkReply = { ok: true };

function refuse(code: ErrorCodeWire, message: string): LinkReply {
  return { ok: false, error: { code, message } };
}

function fromRefusal(r: Refusal | null): LinkReply {
  return r === null ? OK : refuse(r.code, r.message);
}

export const UNKNOWN_WORKSPACE = "That workspace is not open in Claudesk.";
const NOT_READY = "Claudesk is still starting up.";
const NO_PICKER = "The project picker is not open.";
const PANEL_LOADING =
  "That workspace's right panel is still loading. Try again in a moment.";

const PROMPT_NOT_FRONT =
  "The Prompt is not the tab in front in that workspace, so nothing was typed.";

/**
 * Act on one request. Never throws: a throw from a handle answers `internal`. `push` is the token
 * for the outcome an open or a create owes later.
 */
export async function answerRequest(
  req: LinkRequest,
  push?: number,
): Promise<LinkReply> {
  try {
    switch (req.type) {
      case "list_projects":
        return { ok: true, push: await projectsMessage() };
      case "open_project":
        if (push === undefined)
          return refuse("internal", "Claudesk could not route that request.");
        return fromRefusal(openListedProject(req.project_id, push));
      case "list_folders": {
        const r = await foldersMessage(req.root_id);
        return "refused" in r ? fromRefusal(r.refused) : { ok: true, ...r };
      }
      case "open_folder":
        if (push === undefined)
          return refuse("internal", "Claudesk could not route that request.");
        return fromRefusal(await openFolder(req.folder_id, push));
      case "create_folder":
        if (push === undefined)
          return refuse("internal", "Claudesk could not route that request.");
        return fromRefusal(await createProject(req.root_id, req.name, push));
      case "new_workspace": {
        const app = appTargets();
        if (!app) return refuse("internal", NOT_READY);
        // With no workspace open the full-screen picker IS the window: nothing to open, and
        // nothing went wrong, so this succeeds as what ⌘⇧N would do there (nothing).
        app.openPicker();
        return OK;
      }
      case "picker": {
        // The picker's own selection model (operator decision Q1): the same one ↑/↓/⏎ drive
        // in its filter box.
        if (req.action === "cancel") {
          const c = pickerCancelTarget();
          if (!c)
            return refuse(
              "surface_absent",
              pickerTargets()
                ? "The project picker is the whole window here; there is nothing to close."
                : NO_PICKER,
            );
          c.cancel();
          return OK;
        }
        const p = pickerTargets();
        if (!p) return refuse("surface_absent", NO_PICKER);
        const done =
          req.action === "enter"
            ? p.enter()
            : p.move(req.action === "up" ? -1 : 1);
        return done
          ? OK
          : refuse(
              "surface_absent",
              "The project picker has no projects to pick.",
            );
      }
      default:
        break;
    }

    const ws = workspaceTargetsFor(req.workspace_id);
    if (!ws) return refuse("unknown_workspace", UNKNOWN_WORKSPACE);

    switch (req.type) {
      case "focus_workspace": {
        const app = appTargets();
        if (!app) return refuse("internal", NOT_READY);
        app.promote(req.workspace_id);
        noteFocus(req.workspace_id, "terminal");
        ws.focusTerminal();
        return OK;
      }
      case "run_command":
        if (req.command === "show_docs" || req.command === "show_prompt") break; // the right half's, below
        return fromRefusal(await ws.runCommand(req.command));
      case "answer_trust":
        return fromRefusal(
          await answerStartup(req.workspace_id, "trust", req.trust, push),
        );
      case "answer_bypass":
        return fromRefusal(
          await answerStartup(req.workspace_id, "bypass", req.accept, push),
        );
      case "keys":
        // Where the keys land is the half the phone NAMED, else the workspace's FOCUS RECORD;
        // never `document.activeElement` (one global focus; background workspaces are `inert`).
        // Naming a half leaves the record alone.
        if (
          req.panel === "left" ||
          (req.panel === undefined &&
            focusRecordFor(req.workspace_id) === "terminal")
        )
          return fromRefusal(await ws.terminalKeys(req.keys));
        break;
      case "scroll":
        if (req.panel === "left")
          return fromRefusal(await ws.scrollTerminal(req.lines));
        break;
    }

    // The rest act on the right half (the Prompt panel and the front tab).
    const panel = panelTargetsFor(req.workspace_id);
    if (!panel) return refuse("surface_absent", PANEL_LOADING);
    switch (req.type) {
      case "deliver_text": {
        // Arch §E delta 8: an empty text is a no-op success.
        if (req.text === "") return OK;
        const r = panel.deliverText(req.text);
        if (r) return fromRefusal(r);
        // The phone's keys now land in this Prompt; on the center stage the operator sees it
        // too (⌘⇧O's path). Never sends, never activates the window.
        noteFocus(req.workspace_id, "prompt");
        if (appTargets()?.centerStage() === req.workspace_id)
          panel.frontPrompt(ws.mayTakeFocus());
        return OK;
      }
      case "keys":
        // Only a NAMED right half needs the Prompt in front: the record can point at a Prompt
        // behind another tab (`deliver_text` into a background workspace), and those keys work.
        if (req.panel === "right" && rightTabFor(req.workspace_id) !== "prompt")
          return refuse("surface_absent", PROMPT_NOT_FRONT);
        return fromRefusal(panel.promptKeys(req.keys));
      case "run_command":
        // Only the `show_*` two get here. Neither promotes the workspace nor activates the window:
        // another app may be in front.
        if (req.command === "show_prompt") {
          panel.frontPrompt(ws.mayTakeFocus());
          noteFocus(req.workspace_id, "prompt");
          return OK;
        }
        // Like ⌘⇧K, `show_docs` leaves the focus record alone.
        return fromRefusal(panel.showDocs());
      case "send_prompt": {
        const r = await panel.sendPrompt();
        if (r) return fromRefusal(r); // nothing was sent: the keys stay where they were
        // What comes next answers Claude Code, so the keys go back to its terminal.
        noteFocus(req.workspace_id, "terminal");
        if (
          appTargets()?.centerStage() === req.workspace_id &&
          ws.mayTakeFocus()
        )
          ws.focusTerminal();
        return OK;
      }
      case "scroll":
        return fromRefusal(panel.scrollRight(req.lines));
    }
    return refuse("internal", "Claudesk could not route that request.");
  } catch (e) {
    console.warn(`companion link: ${req.type} failed`, e);
    return refuse(
      "internal",
      "Claudesk hit an error carrying out that request.",
    );
  }
}

interface RequestEvent {
  req_id: number;
  request: LinkRequest;
  push?: number;
}

/** Answer `companion-request` events for the app's lifetime. Mounted once, in App. */
export function useLinkBridge(): void {
  useTauriListen<LinkStateView>(LINK_STATE_EVENT, (e) => {
    if (!e.payload.connected) forgetHandedOutIds();
  });
  useTauriListen<RequestEvent>(REQUEST_EVENT, (e) => {
    const { req_id, request, push } = e.payload;
    void answerRequest(request, push).then((result) =>
      invoke("companion_reply", { reqId: req_id, result }).catch((err) =>
        console.warn(`companion link: replying to ${request.type} failed`, err),
      ),
    );
  });
}
