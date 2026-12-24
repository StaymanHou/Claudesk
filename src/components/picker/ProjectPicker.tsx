// WP6 — Project Picker (real config store).
//
// VSCode-style entry surface: a filterable list of recent projects + an "Open
// Folder" button. Recents come from the Rust config store (projects.json) via
// the `list_projects` IPC command, ordered most-recently-opened first. Clicking
// a recent records the open (`record_open`) then calls `onOpen(path)`. "Open
// Folder…" opens the native directory dialog, persists the pick (`add_project`),
// then opens it. The per-row × deletes the project from the store
// (`remove_project`) — manual delete only, nothing auto-evicts.
//
// Recents semantics (confirmed with operator during WP5 verify-human): the list
// KEEPS EVERY project indefinitely. With 20+ rotating projects the list is
// scrollable and the always-present filter box narrows it by substring.
//
// Phase posture: WP6 wires the real store + dialog (replacing WP5's mock data and
// mocked folder stub). The opened workspace is still the WP5 mock workspace until
// WP7 swaps in a PTY-backed CC session.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { pruneToastMessage } from "./pruneToast";
import { mapIpcError } from "./ipcError";
import { ProjectModelHints } from "./ProjectModelCell";
import {
  listProfiles,
  PROFILES_CHANGED_EVENT,
  missingProfileRefusal,
  type Profile,
} from "../../state/profiles";
import {
  applyCommittedAgent,
  applyCommittedDriveMode,
  withoutContinue,
  applyCommittedProfile,
  applyCommittedModel,
} from "./applyCommittedModel";
import type { DriveMode } from "../../cc/driveMode";
import {
  PROJECT_DRIVE_MODE_EVENT,
  type ProjectDriveModeChanged,
} from "../../cc/driveModeIpc";
import {
  actionForIntent,
  rowAffordances,
  type OpenIntent,
} from "./announceRow";
import { useWorkflowFeaturesEnabled } from "../../state/useWorkflowFeaturesEnabled";
import { isWorkflowApplicable } from "../../state/workflowApplicable";
import {
  readAgent,
  type Agent,
  type AgentAvailability,
} from "../../state/agentCaps";
import { getAgentAvailability } from "../../state/agentIpc";
import { useHostSubstrates } from "../../state/useHostSubstrate";
import { hostFromOpenCheck, hostSubstrateFor } from "../../state/hostSubstrate";
import type { AnnounceMap, AutoResumeAction } from "../../state/predictAction";
import { NO_TEXT_ASSIST } from "../noTextAssist";
import { PickerRow } from "./PickerRow";
import { AddRemoteForm } from "./AddRemoteForm";
import { addProject, type InitialSettings } from "./addProjectIpc";
import { NewProjectSheet } from "./NewProjectSheet";
import { sheetFolderName, type SheetContext } from "./newProjectSheetLines";
import {
  pathLineFor,
  remoteAskSpec,
  remoteOpenPlan,
  remoteSearchText,
  type RemoteAskChoice,
  type RemoteAskKind,
  type RemoteOpenCheck,
  type RemoteStartSignals,
} from "./remoteRow";
import { ConfirmModal } from "../workspace/editor/ConfirmModal";
import { orderPickerRows } from "./pickerOrder";
import { clampHighlight, moveHighlight } from "./pickerHighlight";
import { registerPickerTargets } from "../../companion/companionTargets";

// A picker toast is either an INFO note (e.g. "removed N stale projects" on mount) or
// an ERROR (an IPC rejection that must surface, not be swallowed — the WP6 MAJOR). The
// kind drives styling; both are dismissible.
type PickerToast = {
  kind: "info" | "error";
  message: string;
  /** M17 WP3 — an optional action button (e.g. Remove on a remote row whose folder is gone). */
  action?: { label: string; run: () => void };
};

// Mirrors the Rust `Project` serialization (`path` serializes as `project_path`).
// Only the fields the picker reads are typed here. `last_opened_at` / `last_closed_at` are
// read by the row order (M16.5 WP5 5.7, `pickerOrder.ts`).
//
// `default_model` IS read: it seeds each row's model cell. Typing it here is what
// removed an N+1 — the cell used to re-fetch this exact value per row via
// `project_get_default_model`, and every such read re-read + re-parsed + re-sorted the
// whole `projects.json` to keep one field. `list_projects` already returns it on the
// wire; the field was simply absent from this interface. Optional because the Rust side
// is `Option<String>` and may omit it entirely.
//
// `default_drive_mode` is read for the SAME reason as of M12 WP4c — it seeds the second line
// of that same cell. ⚠️ This comment previously said the field was "unused by this
// component", which is no longer true. The Rust side is pinned to keep this on the wire by
// `tests::the_drive_mode_is_serialized_onto_the_list_projects_wire`.
//
// ⚠️ **NARROWED at M13.5 WP4:** this comment used to add that there is "deliberately no
// `project_get_default_drive_mode` command to fall back on". That command NOW EXISTS — for the
// WORKSPACE surface, which has no project record to seed from. The rule it protected is
// unchanged and still binds HERE: the picker must never call it per row, because that is the
// N+1 M11.5's repair (B) removed. Pinned by `driveModeIpc.test.ts`'s
// "the PICKER never reads the drive mode per row", which asserts THIS file's source.
export interface RecentProject {
  display_name?: string;
  project_path: string;
  default_model?: string | null;
  default_drive_mode?: DriveMode | null;
  /** F-b — the profile this row spawns under. Absent / `null` = the default profile. */
  profile?: string | null;
  /** Unix epoch ms. The order's fallback when `last_closed_at` is absent. */
  last_opened_at?: number | null;
  /** M16.5 WP5 (5.7) — unix epoch ms of the last workspace close; the row order's key. */
  last_closed_at?: number | null;
  /**
   * M17 WP2 — set when this row's CC session runs on another Mac over SSH. Absent / `null` = a
   * local project. ⚠️ For a remote row `project_path` is its `ssh://host/abs/path` identity key,
   * NOT a local path (`config_store::remote_key`), so every path-keyed IPC works unchanged.
   */
  remote?: RemoteTarget | null;
  /**
   * M19 — which agent CLI this row runs, as the unvalidated stored string. Absent / `null` =
   * Claude Code. ⚠️ Never read it raw: `readAgent(row.agent)` then `agentCaps`
   * (`src/state/agentCaps.ts`). An unknown value reads as Claude Code (M19 WP4 operator ruling).
   */
  agent?: string | null;
}

/** M17 WP2 — mirrors `config_store::RemoteTarget`: an ssh destination + an absolute remote path. */
export interface RemoteTarget {
  host: string;
  path: string;
}

// Pure, testable filter predicate. Case-insensitive substring match on the
// display name and the path. An empty/blank query matches everything.
export function matchesFilter(project: RecentProject, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (q === "") return true;
  const name = (project.display_name ?? "").toLowerCase();
  const path = project.project_path.toLowerCase();
  // M17 — a remote row also matches on `user@host:path`, which its `ssh://` key does not contain
  // verbatim (`host:/abs` vs `ssh://host/abs`); the row SHOWS the path and the short host apart.
  const remote = remoteSearchText(project).toLowerCase();
  return name.includes(q) || path.includes(q) || remote.includes(q);
}

interface ProjectPickerProps {
  /**
   * Open a project. `action` is the auto-resume action to fire on spawn (M12 WP3), or
   * `null` to open plainly.
   *
   * ⚠️ The action is RE-DERIVED at click time from the current announce map, never read
   * from the rendered label — WP1 Verdict (b)'s load-bearing rule. That is what makes a
   * stale announcement harmless (worst case: a label promised something and nothing fires,
   * never a WRONG action).
   *
   * `intent` (P4.6) is which door was used. It is carried SEPARATELY from `action` because it
   * cannot be recovered from it: `action === null` means both "the no-fire door" and "the row
   * door with no signal", and the backend must suppress the argv arm for the first but not the
   * second. Passing only `action` is what let the `⏵` door resume anyway.
   */
  onOpen: (
    projectPath: string,
    action: AutoResumeAction,
    intent: OpenIntent,
    /**
     * M19 WP4 — the row's agent, carried onto the new workspace (`Workspace.agent`), by the read
     * rule (`readAgent`: an unknown stored value is Claude Code).
     */
    agent: Agent,
  ) => void;
  // M9 WP6a — the time-analytics dashboard is a GLOBAL (all-projects) surface, so it
  // must be reachable from the picker scene at launch, not only after a workspace opens
  // (SURFACE-2026-07-08-M9-WP6A-DASHBOARD-FROM-PICKER). When provided, the picker shows an
  // analytics entry point that toggles the same single <GlobalDashboard> App.tsx owns.
  // OPTIONAL here (unlike Filmstrip's required `onOpenDashboard`) on purpose: the picker can
  // render before App wires the handler, and it guards the absence (the entry point just hides);
  // the filmstrip only ever mounts with a live handler, so it requires it.
  onOpenDashboard?: () => void;
  // M10.9 WP2 Phase 4 — open the app-global Settings panel. Same shape as
  // `onOpenDashboard`: the picker renders a header entry point that opens the single
  // <SettingsPanel> App.tsx owns; optional, and the button hides when unwired.
  //
  // Added AFTER the strip migration, on operator review: WP1's verdict specified ⌘, and a
  // Settings… menu item as the entry points, and nobody asked whether a chord plus a menu
  // item is enough DISCOVERY for the surface that had just become the only home for four
  // settings. The Analytics button sitting alone in this header made the asymmetry
  // obvious — two app-global overlays, one with a visible affordance and one without.
  //
  // This is NOT re-adding the settings strip. The strip was four CONTROLS costing ~148px
  // of vertical space above the project list; this is one icon in a header row that
  // already exists (zero added vertical space), and it OPENS the panel rather than
  // hosting settings — so the "settings in four places" trap stays closed.
  //
  // NOTE: `onCheckForUpdates` moved to SettingsPanel along with the update-notifications
  // toggle it sat beside — the picker no longer hosts any settings CONTROLS.
  onOpenSettings?: () => void;
  /**
   * M16.5 WP5 (5.7) — the project paths of the workspaces already open (or opening). Those
   * rows go to an "Open" group at the BOTTOM, marked: at the top they were "useless
   * information" (operator, 2026-11-02). Absent = nothing open (the launch picker).
   */
  openProjectPaths?: readonly string[];
}

export function ProjectPicker({
  onOpen,
  onOpenDashboard,
  onOpenSettings,
  openProjectPaths = [],
}: ProjectPickerProps) {
  const [recents, setRecents] = useState<RecentProject[]>([]);
  const [filter, setFilter] = useState("");
  // The picker toast: an info note (prune-on-mount) or a surfaced IPC error. `null` =
  // no toast (the common case). Both kinds are dismissible.
  const [toast, setToast] = useState<PickerToast | null>(null);
  // M20 WP2 — the UNLISTED folder Open Folder… picked, waiting on the new-project sheet; `null`
  // = no sheet. Nothing is persisted while it is set.
  const [pendingNewProject, setPendingNewProject] = useState<string | null>(
    null,
  );
  // M17 WP2 — whether the "Add remote project…" form is showing.
  const [addingRemote, setAddingRemote] = useState(false);
  // M12 WP3 — the batched auto-resume announcement. ONE call for the whole
  // list, at open and after an agent or profile change (never a per-row probe: M11.5 WP1's
  // review found the model cell issuing an IPC read per row for a value already on the wire,
  // and this is the same surface). `{}` until it resolves.
  //
  // ⚠️ NOT `{}` forever when the gate is off — that claim predates the 2026-08-05 move to a
  // PER-ARM gate and was corrected at the 2026-08-12 paydown sweep. The ungated `--continue`
  // arm still yields entries with the gate off (it reads Claudesk's own store and serves every
  // Claude Code user); only the `/session-restore` arm is suppressed. Found by grepping the
  // CLAIM repo-wide rather than trusting the two sites the backlog entry named — the
  // scope-list-is-a-floor rule, earning its keep again.
  // (`SURFACE-2026-08-05-QUALITY-WP3-STALE-WHOLE-FEATURE-GATE-DOCS`.)
  const [announceMap, setAnnounceMap] = useState<AnnounceMap>({});
  // M19 WP4 Phase 2 — which agents' CLIs are usable: resolved once per app run (backend), read
  // ONCE per picker mount here and handed to every row (the `listProfiles` precedent; never a
  // per-row IPC). Empty until it lands, which offers no agent line.
  const [agentAvailability, setAgentAvailability] = useState<AgentAvailability>(
    {},
  );
  useEffect(() => {
    let cancelled = false;
    getAgentAvailability()
      .then((av) => {
        if (!cancelled) setAgentAvailability(av);
      })
      .catch((e) => {
        console.warn("[claudesk] agent_availability failed:", e);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  // M17 WP5 (R-4) — the open waiting on dialog A / B, or null.
  const [pendingAsk, setPendingAsk] = useState<{
    projectPath: string;
    intent: OpenIntent;
    kind: RemoteAskKind;
    message: string;
  } | null>(null);
  // F-b — the listed profiles, read ONCE for the whole picker (never per row) and re-read on
  // `profiles-changed` (adopt / remove in Settings), so a removed profile's rows turn "missing"
  // without reopening the picker.
  const [profiles, setProfiles] = useState<Profile[]>([]);
  useEffect(() => {
    let cancelled = false;
    const load = () =>
      listProfiles()
        .then((list) => {
          if (!cancelled) setProfiles(list);
        })
        .catch((e) => {
          console.warn("[claudesk] profiles_list failed:", e);
        });
    void load();
    const un = listen(PROFILES_CHANGED_EVENT, () => void load());
    return () => {
      cancelled = true;
      void un.then((f) => f());
    };
  }, []);
  // The M10.9 gate seam. Read the HOOK — never the underlying Tauri command ad hoc and
  // never the raw getter wrapper (a one-shot read never re-syncs on the broadcast). Both
  // bypass shapes are scanned by the OFF-invariant guard, whose scan is a plain substring
  // match over source: it cannot tell a real call from prose, so this comment deliberately
  // does NOT spell either forbidden identifier. Naming them here would flag this file as an
  // offender. See `useWorkflowFeaturesEnabled.ts` for the full contract.
  // F-b ruling 4 — the RAW gate, deliberately named `gateOn`: the picker spans many rows, so it
  // cannot wrap the hook directly. Every read goes through `isWorkflowApplicable(gateOn, <row>)`,
  // and `workflowApplicableGuard.test.ts` fails on any bare use of `gateOn`.
  const gateOn = useWorkflowFeaturesEnabled();
  // M18 WP4 — the funnel's host input for every row: one store read for the whole list
  // (`hostSubstrateFor(path, hostMap)` per row: local → "local", remote → its host's substrate,
  // or undefined = not yet probed → closed). A list with no remote row starts nothing.
  const hostMap = useHostSubstrates(recents.some((p) => p.remote != null));
  // NOTE (M10.9 WP2 Phase 4): the three app-global settings states that used to live here
  // (ccPermissionMode / timeTrackingEnabled / updateNotificationsEnabled), together with
  // their seed+listen effects and optimistic-set handlers, MOVED to the Settings panel —
  // they were not duplicated. The shared discipline they hand-copied three times now
  // lives once in components/settings/useSettingControl.ts.

  // The one announce read: at mount, and again after an agent or profile change. Only the NEWEST
  // read applies, so a slow older one cannot put a retired label back. A failed read keeps the map
  // as it is and is logged, never toasted: a missing announcement only costs a click.
  const announceRead = useRef(0);
  const readAnnouncements = useCallback(async () => {
    const mine = ++announceRead.current;
    try {
      const announced = await invoke<AnnounceMap>("picker_announce_actions");
      if (mine === announceRead.current) setAnnounceMap(announced);
    } catch (e) {
      console.warn(
        "picker_announce_actions failed; the announcements were not updated",
        e,
      );
    }
  }, []);

  // A changed agent or profile clears the row's unclean-exit flag backend-side, so its
  // `↻ continue` goes at once (operator, M19 WP4: "after switching, the ↻ continue state should
  // just be reset and gone"). ⚠️ Then re-read: the flag BEATS `.session.md`, so a restore pointer
  // may have been hidden under the entry just dropped, and dropping alone would skip that restore.
  const retireContinue = useCallback(
    (projectPath: string) => {
      setAnnounceMap((m) => withoutContinue(m, projectPath));
      void readAnnouncements();
    },
    [readAnnouncements],
  );

  // False until the first list load settles, either way. Open Folder… waits for it: "is this
  // folder listed?" is answered from `recents`, which says no to everything until then.
  const [listSettled, setListSettled] = useState(false);

  useEffect(() => {
    // Load recents on mount. First prune any project whose folder was deleted
    // between sessions (`prune_missing_projects` returns the dropped records), then
    // list the survivors. A `cancelled` guard avoids a state update if the picker
    // unmounts before the IPC resolves.
    //
    // M4 WP2 P4.1 — a failed prune/list is SURFACED, not swallowed: previously the
    // catch was empty, so a malformed projects.json read as "no projects yet" (the
    // deferred WP6 MAJOR). First-run-empty is NOT an error: the backend returns []
    // when projects.json is absent, which resolves normally (no toast).
    let cancelled = false;
    void (async () => {
      try {
        const dropped = await invoke<RecentProject[]>("prune_missing_projects");
        if (cancelled) return;
        const pruneMsg = pruneToastMessage(dropped);
        if (pruneMsg !== null) setToast({ kind: "info", message: pruneMsg });
        const projects = await invoke<RecentProject[]>("list_projects");
        if (!cancelled) setRecents(projects);
        // M12 WP3 — ONE announce call for the whole list, alongside the existing two. Read
        // AFTER the list so a slow stat never delays the rows appearing; a row simply gains
        // its announcement a moment later. Gate-checked server-side, so this returns `{}`
        // without statting anything when the workflow layer is off.
        //
        // It never throws: an announce failure must NOT take down the project list, which is
        // the picker's actual job.
        if (!cancelled) void readAnnouncements();
      } catch (e) {
        if (!cancelled)
          setToast({ kind: "error", message: mapIpcError("load projects", e) });
      } finally {
        if (!cancelled) setListSettled(true);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [readAnnouncements]);

  /** M17 WP5 — attach to a live remote session (the reconnect door): stamp recency, open. */
  async function openReconnect(projectPath: string, agent: Agent) {
    try {
      await invoke("record_open", { path: projectPath });
      onOpen(projectPath, null, "reconnect", agent);
    } catch (e) {
      setToast({ kind: "error", message: mapIpcError("open project", e) });
    }
  }

  /**
   * M17 WP5 (R-4) — the operator's answer to dialog A / B. End: end the remote session, then run
   * the open again through the same funnel and door (the check now finds no live session, so the
   * two-signal rule decides, with the flag as the earlier close left it). Reconnect: attach.
   * Cancel: nothing opens and nothing changes (the record keeps saying what is true).
   */
  async function resolveAsk(choice: RemoteAskChoice) {
    const ask = pendingAsk;
    setPendingAsk(null);
    if (ask === null || choice === "cancel") return;
    if (choice === "reconnect") {
      await openReconnect(
        ask.projectPath,
        readAgent(
          recents.find((r) => r.project_path === ask.projectPath)?.agent,
        ),
      );
      return;
    }
    setToast({ kind: "info", message: "Ending the remote session…" });
    try {
      await invoke("remote_end_session", { projectPath: ask.projectPath });
    } catch (e) {
      setToast({
        kind: "error",
        message: mapIpcError("end the remote session", e),
      });
      return;
    }
    await handleOpenRecent(ask.projectPath, ask.intent);
  }

  /**
   * Open a project via one of the two doors.
   *
   * ⚠️ **BOTH row doors funnel through here** — the row click (`"fire"`) and the ⊘
   * (`"no-fire"`). The one other open path is the remote dialogs' Reconnect
   * ([`openReconnect`]), which attaches to a session that is already running, so it has no
   * action to re-derive; it keeps its own recency stamp and error toast. That is deliberate: a second open path would be a second place for the
   * recency stamp, the error handling, and the re-derivation to drift, and only one of them
   * would get fixed when a bug appeared. `intent` is the ONLY difference between them.
   *
   * ⚠️ The action is **re-derived here, at click time**, from the current announce map —
   * never read back from the rendered label. WP1 Verdict (b): *the announcement is a
   * prediction, never the input to the action.* `.session.md` can vanish while the picker
   * is open, so the label can be stale; re-deriving makes that harmless (a label that
   * promised something and nothing fires) instead of wrong (firing a restore whose pointer
   * is gone).
   */
  async function handleOpenRecent(
    projectPath: string,
    intent: OpenIntent = "fire",
  ) {
    // Re-derive, do not read the label. `rowAffordances` is the same function the row
    // rendered with, called fresh — so a signal that changed since render is reflected.
    const row = recents.find((r) => r.project_path === projectPath);
    // M17 WP3 — a REMOTE row is checked HERE, in the funnel both doors share, and BEFORE
    // `record_open`: the row is re-validated, its host link brought up, and its folder confirmed
    // to still exist. A failure opens nothing (no empty workspace, no recency stamp) and says why;
    // a missing folder also offers Remove, never removing by itself.
    // M17 WP5 (R-2): the open check found the session still running and left so by Claudesk.
    let reconnect = false;
    // M17 WP5 Phase 2 (AC-3.3): a remote START derives its action from the check's signals (read
    // over the link at click time), never from the picker's map, whose remote entry is a label
    // from the LOCAL record and cannot know the remote `.session.md`.
    let announce: AnnounceMap = announceMap;
    // M18 WP4 — a remote START's funnel host input is the substrate its check just observed.
    let remoteStart: RemoteStartSignals | null = null;
    if (row?.remote != null) {
      setToast({ kind: "info", message: `Connecting to ${row.remote.host}…` });
      let check: RemoteOpenCheck;
      try {
        check = await invoke<RemoteOpenCheck>("remote_open_check", {
          projectPath,
        });
      } catch (e) {
        setToast({
          kind: "error",
          message: mapIpcError("open remote project", e),
        });
        return;
      }
      const plan = remoteOpenPlan(projectPath, check);
      if (plan.open === null) {
        setToast({
          kind: "error",
          message: plan.message,
          action: plan.offerRemove
            ? {
                label: "Remove",
                run: () => {
                  setToast(null);
                  void handleRemove(projectPath);
                },
              }
            : plan.offerRetry
              ? {
                  // M17 WP5 (AC-5.4) — an unreachable host is never a fallback: Retry re-runs
                  // the same check through the same funnel and door.
                  label: "Retry",
                  run: () => {
                    setToast(null);
                    void handleOpenRecent(projectPath, intent);
                  },
                }
              : undefined,
        });
        return;
      }
      setToast(null);
      // M17 WP5 (R-4) — a live session Claudesk did not leave running: ask, open nothing yet.
      if (plan.open === "ask") {
        setPendingAsk({
          projectPath,
          intent,
          kind: plan.kind,
          message: plan.message,
        });
        return;
      }
      if (plan.open === "reconnect") reconnect = true;
      else announce = plan.announce;
      if (check.kind === "start") remoteStart = check;
    }
    // F-b A.6 — a row naming an unlisted profile opens NOTHING. The backend would refuse the
    // spawn anyway; refusing here means no empty workspace is minted for it.
    const refusal = missingProfileRefusal(row?.profile, profiles);
    if (refusal !== null) {
      setToast({ kind: "error", message: refusal });
      return;
    }
    // M19 WP4 — the row's agent rides onto the new workspace (`Workspace.agent`). An unknown
    // stored value reads as Claude Code (operator ruling, Phase 2 verify-human).
    const rowAgent = readAgent(row?.agent);
    // M17 WP5 (R-2): ATTACH to the live session, firing nothing. The row's announced action is
    // not consulted: it predicted from the local record, and the check has decided.
    if (reconnect) {
      await openReconnect(projectPath, rowAgent);
      return;
    }
    const { action } = rowAffordances(
      projectPath,
      announce,
      isWorkflowApplicable(
        gateOn,
        row?.profile ?? null,
        remoteStart !== null
          ? hostFromOpenCheck(remoteStart)
          : hostSubstrateFor(projectPath, hostMap),
        rowAgent,
      ),
    );
    // Stamp recency before handing off so the next list_projects reflects it. A
    // rejection surfaces as an error toast (P4.2) — never dropped as an unhandled
    // promise rejection. We do NOT proceed to onOpen if recording failed, since the
    // store is in an unknown state. BOTH doors record the open; only the firing differs.
    try {
      await invoke("record_open", { path: projectPath });
      // ⚠️ P4.6 — `intent` is passed ALONGSIDE the action, not folded into it.
      // `actionForIntent` correctly nulls the action on the no-fire door, but `null` is
      // ambiguous downstream (it also means "row door, no signal"), and the backend needs the
      // unambiguous door to gate the argv arm. Folding them was the shipped defect.
      onOpen(projectPath, actionForIntent(action, intent), intent, rowAgent);
    } catch (e) {
      setToast({ kind: "error", message: mapIpcError("open project", e) });
    }
  }

  async function handleOpenFolder() {
    try {
      const picked = await openDialog({ directory: true });
      if (typeof picked !== "string") return; // user cancelled (null) or multi (array)
      // M20 WP2 — an UNLISTED folder gets the new-project sheet first (`arch/session-resumption.md`
      // §S.1). "Listed?" is the exact `project_path` equality `add_or_touch` makes, read from
      // `recents`; it is only a ROUTING HINT: `recents` can be stale, and the backend applies the
      // sheet's `initial` on insert only, so a path listed meanwhile is touched, never reset.
      if (!recents.some((r) => r.project_path === picked)) {
        setToast(null);
        setPendingNewProject(picked);
        return;
      }
      await addAndOpen(picked, undefined);
    } catch (e) {
      setToast({ kind: "error", message: mapIpcError("open folder", e) });
    }
  }

  // Add (or touch) `picked` and open it: a re-picked LISTED folder (`initial` undefined, sent as
  // `null`) and the sheet's Open (its draft as `initial`) share this one path. Throws on an IPC
  // error; each caller decides where the message goes.
  async function addAndOpen(
    picked: string,
    initial: InitialSettings | undefined,
  ) {
    // `add_project` returns the persisted record; reflect it in local `recents`
    // immediately so a newly-added folder appears at the top without a remount
    // (symmetry with `handleRemove`, which prunes locally — fixes the
    // add-no-refresh asymmetry that surfaced once the picker stays mounted in the
    // multi-workspace shell). Prepend-and-dedup: a re-added existing path moves to
    // the front (matching the backend's most-recently-opened-first ordering).
    const added = await addProject(picked, initial);
    setRecents((rs) => [
      added,
      ...rs.filter((r) => r.project_path !== added.project_path),
    ]);
    // M12 WP3 — "Open Folder…" NEVER auto-fires. Explicit `null` rather than relying on
    // the newly-added path being absent from `announceMap`: it happens to be absent
    // (the map was fetched at mount, before this folder existed), but that is a
    // coincidence of fetch timing, not a decision — and a future focus-refresh of the map
    // would silently turn this into an auto-fire.
    //
    // The decision itself: a folder you just picked from a dialog is a deliberate,
    // explicit act on a project that may be brand new to Claudesk. Firing a resumption
    // command into it would act on state the user has not seen. It goes through the
    // recents row on the NEXT open, where the announcement is visible first.
    //
    // ⚠️ P4.6 — `"no-fire"` is passed EXPLICITLY, and it is load-bearing here in a way the
    // `null` action above is not. This path could reach a project whose unclean flag is set
    // (re-picking a folder already in recents), and the ARGV arm is resolved from that flag in
    // the backend — so `null` alone would have let "Open Folder…" resume, exactly as it let the
    // `⏵` door resume. The comment above reasons carefully about not relying on coincidence;
    // before P4.6 the argv arm was a second coincidence it did not know about.
    // M19 WP4 — the opened workspace runs the RECORD's agent: a re-picked folder keeps its row's,
    // and a sheet-added one gets what the sheet chose (the record is the backend's word on both).
    onOpen(picked, null, "no-fire", readAgent(added.agent));
  }

  // M20 WP2 — the sheet's Open. Resolves to the message to show IN the sheet (it stays open on
  // an error: the toast would sit behind its backdrop), or `null` once the folder is open.
  async function submitNewProject(
    path: string,
    initial: InitialSettings,
  ): Promise<string | null> {
    try {
      await addAndOpen(path, initial);
      setPendingNewProject(null);
      return null;
    } catch (e) {
      return mapIpcError("open folder", e);
    }
  }

  // M20 WP2 — the sheet's inputs, from the picker's once-per-mount reads (no IPC per sheet).
  // ⚠️ The funnel is built HERE, where its inputs have their seams: the raw gate is read only as
  // `isWorkflowApplicable`'s first argument, the host comes from `hostSubstrateFor` (a local path
  // → "local"), and the agent through `readAgent` (`workflowApplicableGuard.test.ts`).
  const sheetCtx: SheetContext | null =
    pendingNewProject === null
      ? null
      : {
          availability: agentAvailability,
          profiles,
          workflowApplicable: (profile, agent) =>
            isWorkflowApplicable(
              gateOn,
              profile,
              hostSubstrateFor(pendingNewProject, hostMap),
              readAgent(agent),
            ),
        };

  // Fold a persisted model override back into `recents`, so each row's cell re-seeds from
  // a truthful value after an unmount (a filter round-trip unmounts filtered-out rows).
  // `applyCommittedModel` is PURE — computing the next state is the only thing a state
  // updater may do. StrictMode double-invokes updaters, so a side effect in here would
  // fire twice (the M10.9 WP2 double-write defect); there is deliberately none.
  const handleModelCommitted = useCallback(
    (projectPath: string, model: string | null) => {
      setRecents((rs) => applyCommittedModel(rs, projectPath, model));
    },
    [],
  );

  // Same contract, same purity requirement, for the profile (F-b).
  const handleProfileCommitted = useCallback(
    (projectPath: string, profile: string | null) => {
      setRecents((rs) => applyCommittedProfile(rs, projectPath, profile));
      retireContinue(projectPath);
    },
    [retireContinue],
  );

  // Same contract, for the agent (M19 WP4). ⚠️ Load-bearing beyond the re-seed: the open path
  // reads `row.agent` from `recents`, so without this fold a switched row would still open with
  // its OLD agent until the next `list_projects`.
  const handleAgentCommitted = useCallback(
    (projectPath: string, agent: string | null) => {
      setRecents((rs) => applyCommittedAgent(rs, projectPath, agent));
      retireContinue(projectPath);
    },
    [retireContinue],
  );

  // Same contract, same purity requirement, for the drive mode (M12 WP4c).
  const handleDriveModeCommitted = useCallback(
    (projectPath: string, mode: DriveMode | null) => {
      setRecents((rs) => applyCommittedDriveMode(rs, projectPath, mode));
    },
    [],
  );

  // M13.5 WP4 P3.2 — re-sync when the WORKSPACE surface changes the mode.
  //
  // ⚠️ The picker used to be the only writer, so its own `onDriveModeCommitted` callback was
  // enough to keep `recents` truthful. WP4 added a second writer (the workspace header), and a
  // change made there would otherwise leave this list stale until the next `list_projects` —
  // which is exactly the "two overlapping surfaces must always agree" cost the design prior
  // names. Both directions now flow through the same broadcast.
  //
  // ⚠️ Reuses `applyCommittedDriveMode`, the SAME pure reducer the local commit path uses, so
  // the two entry points cannot diverge on how a row is updated. The payload's `path` needs no
  // filtering here (unlike the workspace's own subscriber, which serves ONE project): the
  // reducer matches on path itself and is a no-op for an unknown one.
  useEffect(() => {
    const un = listen<ProjectDriveModeChanged>(
      PROJECT_DRIVE_MODE_EVENT,
      (e) => {
        setRecents((rs) =>
          applyCommittedDriveMode(rs, e.payload.path, e.payload.mode),
        );
      },
    );
    return () => {
      void un.then((f) => f());
    };
  }, []);

  // M21 WP4 — the ONE selection model (operator decision Q1): a highlighted row, moved by ↑/↓ in
  // the filter box and by the phone's `picker`, opened by ⏎ / the phone's `enter` through the
  // row's own click path (`handleOpenRecent(path)`, the default intent a click uses). The index is
  // over the visible rows in display order (`pickerHighlight.ts`).
  const [highlight, setHighlight] = useState(0);
  // THE visible rows, derived ONCE (M21 WP5, the WP4 review MAJOR): the render's list (Mac
  // ↑/↓/⏎, the rows on screen) and the phone's handle below both read this one value, so the
  // phone's `enter` can never open a row other than the highlighted one. A `useMemo` keeps the
  // hook section contiguous (a plain const between hooks makes the React Compiler skip the
  // component).
  const rows = useMemo(() => {
    const ordered = orderPickerRows(
      recents.filter((r) => matchesFilter(r, filter)),
      openProjectPaths,
    );
    return { ordered, list: [...ordered.available, ...ordered.open] };
  }, [recents, filter, openProjectPaths]);
  // What the phone's handle needs at request time, refreshed after every render (read through a
  // ref so the handle registers once).
  const pickRef = useRef<{ paths: string[]; open: (path: string) => void }>({
    paths: [],
    open: () => {},
  });
  useEffect(() => {
    pickRef.current = {
      paths: rows.list.map((r) => r.project_path),
      open: (path) => void handleOpenRecent(path),
    };
  });
  const highlightRef = useRef(highlight);
  useEffect(() => {
    highlightRef.current = highlight;
  }, [highlight]);
  useEffect(
    () =>
      registerPickerTargets({
        move: (delta) => {
          const n = pickRef.current.paths.length;
          if (n === 0) return false;
          const next = moveHighlight(highlightRef.current, delta, n);
          // Synchronously visible to a phone `enter` that follows before the re-render.
          highlightRef.current = next;
          setHighlight(next);
          return true;
        },
        enter: () => {
          const { paths, open } = pickRef.current;
          if (paths.length === 0) return false;
          open(paths[clampHighlight(highlightRef.current, paths.length)]);
          return true;
        },
      }),
    [],
  );

  async function handleRemove(projectPath: string) {
    try {
      await invoke("remove_project", { path: projectPath });
      setRecents((rs) => rs.filter((r) => r.project_path !== projectPath));
    } catch (e) {
      setToast({ kind: "error", message: mapIpcError("remove project", e) });
    }
  }

  // M16.5 WP5 (5.7): not-open projects by last CLOSED, then the open ones in their own group.
  const ordered = rows.ordered;
  const pickerItems: (
    | { kind: "row"; r: RecentProject; isOpen: boolean }
    | { kind: "open-label" }
  )[] = [
    ...ordered.available.map((r) => ({
      kind: "row" as const,
      r,
      isOpen: false,
    })),
    ...(ordered.open.length > 0 ? [{ kind: "open-label" as const }] : []),
    ...ordered.open.map((r) => ({ kind: "row" as const, r, isOpen: true })),
  ];
  const rowList = rows.list;
  const highlighted = rowList[clampHighlight(highlight, rowList.length)];

  return (
    <div className="picker" data-testid="picker">
      {pendingNewProject !== null && sheetCtx !== null && (
        <NewProjectSheet
          path={pendingNewProject}
          name={sheetFolderName(pendingNewProject)}
          ctx={sheetCtx}
          onCancel={() => setPendingNewProject(null)}
          onSubmit={(initial) => submitNewProject(pendingNewProject, initial)}
        />
      )}
      {pendingAsk !== null && (
        <ConfirmModal
          spec={remoteAskSpec(pendingAsk.kind, pendingAsk.message)}
          onChoose={(choice) => void resolveAsk(choice)}
        />
      )}
      <div className="picker-header">
        <h1>Claudesk</h1>
        {onOpenDashboard && (
          <button
            type="button"
            className="picker-open-dashboard"
            data-testid="picker-open-dashboard"
            aria-label="Open time analytics"
            title="Time analytics (⌘⇧A)"
            onClick={onOpenDashboard}
          >
            {/* Bar-chart glyph — mirrors the Filmstrip analytics button. */}
            <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
              <rect
                x="1"
                y="9"
                width="3"
                height="6"
                rx="0.5"
                fill="currentColor"
              />
              <rect
                x="6.5"
                y="5"
                width="3"
                height="10"
                rx="0.5"
                fill="currentColor"
              />
              <rect
                x="12"
                y="2"
                width="3"
                height="13"
                rx="0.5"
                fill="currentColor"
              />
            </svg>
            <span>Analytics</span>
          </button>
        )}
        {onOpenSettings && (
          <button
            type="button"
            className="picker-open-settings"
            data-testid="picker-open-settings"
            aria-label="Open settings"
            title="Settings (⌘,)"
            onClick={onOpenSettings}
          >
            {/* Gear glyph — the conventional settings mark, sized to match the
                Analytics bar-chart beside it. */}
            <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
              <path
                d="M8 5.4a2.6 2.6 0 1 0 0 5.2 2.6 2.6 0 0 0 0-5.2Zm0 4.1a1.5 1.5 0 1 1 0-3 1.5 1.5 0 0 1 0 3Z"
                fill="currentColor"
              />
              <path
                d="M13.3 8c0-.3 0-.6-.1-.9l1.3-1-1.3-2.2-1.5.6a5.2 5.2 0 0 0-1.5-.9L10 2H7.5l-.2 1.6c-.6.2-1 .5-1.5.9l-1.5-.6-1.3 2.2 1.3 1a5 5 0 0 0 0 1.8l-1.3 1 1.3 2.2 1.5-.6c.4.4.9.7 1.5.9l.2 1.6H10l.2-1.6c.6-.2 1-.5 1.5-.9l1.5.6 1.3-2.2-1.3-1c0-.3.1-.6.1-.9Zm-1.2 1.4.2.1 1 .8-.5.9-1.2-.5-.3.3c-.4.4-.9.7-1.4.8l-.4.1-.2 1.3h-1l-.2-1.3-.4-.1a4 4 0 0 1-1.4-.8l-.3-.3-1.2.5-.5-.9 1-.8.2-.1a4 4 0 0 1 0-1.6l-.1-.2-1-.8.5-.9 1.2.5.3-.3c.4-.4.9-.7 1.4-.8l.4-.1.2-1.3h1l.2 1.3.4.1c.5.1 1 .4 1.4.8l.3.3 1.2-.5.5.9-1 .8-.2.2a4 4 0 0 1 0 1.6Z"
                fill="currentColor"
              />
            </svg>
            <span>Settings</span>
          </button>
        )}
      </div>
      {/* M10.9 WP2 Phase 4 — the app-global settings CONTROLS that used to live here
          (permission mode / time tracking / update notifications) MOVED to the ⌘,
          Settings panel. That was the point of the migration: the picker is the surface
          hit on every project open, and the strip spent ~148px above the project list
          doing a job that belongs to a preferences dialog. The project list now starts
          directly below the filter.
          The header gear ABOVE is not a walk-back of that — it opens the panel and costs
          no vertical space (it shares the existing header row with Analytics). Do NOT
          re-add settings CONTROLS here — see components/settings/SettingsPanel.tsx. */}
      {toast !== null && (
        <div
          className={`picker-toast${toast.kind === "error" ? " picker-toast-error" : ""}`}
          role={toast.kind === "error" ? "alert" : "status"}
          data-testid="picker-toast"
          data-toast-kind={toast.kind}
        >
          <span>{toast.message}</span>
          {toast.action !== undefined && (
            <button
              type="button"
              className="picker-toast-action"
              data-testid="picker-toast-action"
              onClick={toast.action.run}
            >
              {toast.action.label}
            </button>
          )}
          <button
            type="button"
            className="picker-toast-dismiss"
            aria-label="Dismiss"
            title="Dismiss"
            onClick={() => setToast(null)}
          >
            ×
          </button>
        </div>
      )}
      <input
        type="search"
        className="picker-filter"
        data-testid="picker-filter"
        {...NO_TEXT_ASSIST}
        placeholder="Filter projects…"
        aria-label="Filter projects"
        // Type-to-filter the moment a picker appears. Both surfaces (the first-open scene
        // and the "+" `PickerOverlay`) MOUNT the picker fresh each time it appears, so a
        // mount-time focus covers every appearance. It also pulls focus out of the CC pane's
        // xterm, where it would otherwise stay (the "+" click takes no focus) and send the
        // keystrokes to CC. `PickerOverlay` hands focus back on dismiss.
        autoFocus
        value={filter}
        onChange={(e) => {
          setFilter(e.target.value);
          // A new filter: the highlight goes back to the first visible row.
          setHighlight(0);
        }}
        // M21 WP4 (operator decision Q1) — ↑/↓ move the highlight, ⏎ opens it, exactly as the
        // phone's `picker` does. ⏎ while an input method is composing (中文) belongs to the IME.
        onKeyDown={(e) => {
          if (e.key === "ArrowDown" || e.key === "ArrowUp") {
            e.preventDefault();
            setHighlight((h) =>
              moveHighlight(h, e.key === "ArrowDown" ? 1 : -1, rowList.length),
            );
          } else if (
            e.key === "Enter" &&
            !e.nativeEvent.isComposing &&
            highlighted !== undefined
          ) {
            e.preventDefault();
            void handleOpenRecent(highlighted.project_path);
          }
        }}
      />
      {/* One shared datalist for every row's model hints (not one per row). */}
      <ProjectModelHints />
      <ul className="picker-recents" data-testid="picker-recents">
        {pickerItems.map((item) => {
          if (item.kind === "open-label") {
            return (
              // A group heading, not a project: `presentation` keeps it out of the list
              // items a screen reader counts and announces.
              <li
                key="picker-open-group"
                className="picker-group-label"
                data-testid="picker-open-group"
                role="presentation"
              >
                Open
              </li>
            );
          }
          const { r, isOpen } = item;
          return (
            <PickerRow
              key={r.project_path}
              r={r}
              isOpen={isOpen}
              highlighted={r.project_path === highlighted?.project_path}
              announceMap={announceMap}
              workflowApplicable={isWorkflowApplicable(
                gateOn,
                r.profile ?? null,
                hostSubstrateFor(r.project_path, hostMap),
                readAgent(r.agent),
              )}
              profiles={profiles}
              onOpenRecent={handleOpenRecent}
              onRemove={handleRemove}
              onModelCommitted={handleModelCommitted}
              onProfileCommitted={handleProfileCommitted}
              agentAvailability={agentAvailability}
              onAgentCommitted={handleAgentCommitted}
              onDriveModeCommitted={handleDriveModeCommitted}
            />
          );
        })}
      </ul>
      <div className="picker-add-actions">
        <button
          type="button"
          data-testid="picker-open-folder"
          disabled={!listSettled}
          onClick={() => void handleOpenFolder()}
        >
          Open Folder…
        </button>
        {/* M17 WP2 — a project whose CC session runs on another Mac over SSH. A picker ACTION,
            not a settings screen (arch §H). */}
        <button
          type="button"
          data-testid="picker-add-remote"
          aria-expanded={addingRemote}
          onClick={() => setAddingRemote((v) => !v)}
        >
          Add Remote Project…
        </button>
      </div>
      {addingRemote && (
        <AddRemoteForm
          onCancel={() => setAddingRemote(false)}
          onAdded={(added) => {
            // Prepend-and-dedup, exactly like "Open Folder…": a re-added remote moves to the top.
            setRecents((rs) => [
              added,
              ...rs.filter((r) => r.project_path !== added.project_path),
            ]);
            setAddingRemote(false);
            setToast({
              kind: "info",
              message: `Added ${added.display_name ?? pathLineFor(added)} on ${added.remote?.host ?? "the remote host"}.`,
            });
          }}
        />
      )}
    </div>
  );
}
