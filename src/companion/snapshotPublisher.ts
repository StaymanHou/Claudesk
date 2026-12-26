// M21 WP3 — the snapshot publisher (arch §F): the webview's half of the phone's read side.
//
// Pure builders for the two messages the webview owns (`workspaces`, `focus`) plus the app-level
// hook that pushes them to Rust with `companion_publish` whenever they change. Rust keeps the last
// copy for the next connect and forwards it to a connected phone; `status` comes from Rust's own
// status subscriber and never through here.
//
// ⚠️ No requestAnimationFrame anywhere: a hidden window gets none, and the phone is a status
// surface seen from ELSEWHERE, so this runs while Claudesk is hidden (the WBS priors note:
// `background-work-only-for-what-is-on-screen` does not fire). The debounce is a plain 50 ms
// timer. Nothing is sent while the link is off.

import { useEffect, useRef, useSyncExternalStore } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { Agent } from "../state/agentCaps";
import type {
  WireLinkOverlay,
  WireWorkspaceState,
} from "../state/workspaceStatus";
import { isRemoteKey } from "../state/workspaceSurfaces";
import {
  commandsFor,
  companionStoreVersion,
  focusSurfaceFor,
  rightTabFor,
  subscribeCompanionStore,
  type CompanionCommand,
  type FocusSurface,
  type RightTab,
} from "./companionStore";

/** One filmstrip tile, as the publisher needs it (filmstrip ORDER is the array order). */
export interface PublisherTile {
  id: string;
  project_path: string;
  display_name: string;
  agent: Agent;
}

export interface WorkspaceItem {
  /** 1–9 as ⌘⇧digit addresses it; `null` past the ninth tile. */
  slot: number | null;
  workspace_id: string;
  name: string;
  display_state: WireWorkspaceState;
  remote: boolean;
  link?: WireLinkOverlay;
  agent: Agent;
  commands: CompanionCommand[];
}

export interface WorkspacesMessage {
  items: WorkspaceItem[];
}

export type FocusPanel = "picker" | FocusSurface;

export interface FocusMessage {
  claudesk_active: boolean;
  workspace_id?: string;
  panel: FocusPanel;
  /** The center stage's front right tab, whatever holds focus; absent with no center stage. */
  right_tab?: RightTab;
}

/** The `workspaces` snapshot: every tile, in filmstrip order. Pure. */
export function buildWorkspacesMessage(
  tiles: readonly PublisherTile[],
  displayStateFor: (id: string) => WireWorkspaceState,
  linkFor: (id: string) => WireLinkOverlay | undefined,
  commands: (id: string) => CompanionCommand[],
): WorkspacesMessage {
  return {
    items: tiles.map((t, i) => {
      const link = linkFor(t.id);
      return {
        slot: i < 9 ? i + 1 : null,
        workspace_id: t.id,
        name: t.display_name,
        display_state: displayStateFor(t.id),
        remote: isRemoteKey(t.project_path),
        ...(link ? { link } : {}),
        agent: t.agent,
        commands: commands(t.id),
      };
    }),
  };
}

/**
 * The `focus` message (arch §F): `picker` while a picker is open; else the center stage's focus
 * surface; `other` with no center stage. Pure.
 */
export function buildFocusMessage(inputs: {
  pickerOpen: boolean;
  centerId: string | null;
  surfaceFor: (id: string) => FocusSurface;
  rightTabOf: (id: string) => RightTab | undefined;
  claudeskActive: boolean;
}): FocusMessage {
  const { pickerOpen, centerId, surfaceFor, rightTabOf, claudeskActive } =
    inputs;
  const rightTab = centerId !== null ? rightTabOf(centerId) : undefined;
  const panel: FocusPanel = pickerOpen
    ? "picker"
    : centerId !== null
      ? surfaceFor(centerId)
      : "other";
  return {
    claudesk_active: claudeskActive,
    ...(centerId !== null ? { workspace_id: centerId } : {}),
    panel,
    ...(rightTab ? { right_tab: rightTab } : {}),
  };
}

/** How long a burst of changes is folded into one publish. Frame-independent. */
export const PUBLISH_DEBOUNCE_MS = 50;

/** Whether the main window has focus: seeded from `document.hasFocus()`, then focus / blur. */
function useWindowActive(): boolean {
  return useSyncExternalStore(
    (cb) => {
      window.addEventListener("focus", cb);
      window.addEventListener("blur", cb);
      return () => {
        window.removeEventListener("focus", cb);
        window.removeEventListener("blur", cb);
      };
    },
    () => document.hasFocus(),
  );
}

/**
 * Push `workspaces` and `focus` to Rust on change, debounced, only while the link is on. Turning
 * the link on publishes once at once-debounced (spec A5), so a phone connecting afterwards gets a
 * fresh copy. Mounted ONCE, in App.
 */
export function useCompanionPublisher(inputs: {
  enabled: boolean;
  tiles: readonly PublisherTile[];
  displayStateFor: (id: string) => WireWorkspaceState;
  linkFor: (id: string) => WireLinkOverlay | undefined;
  centerId: string | null;
  pickerOpen: boolean;
}): void {
  const storeVersion = useSyncExternalStore(
    subscribeCompanionStore,
    companionStoreVersion,
  );
  const claudeskActive = useWindowActive();
  const lastSent = useRef<{ workspaces: string; focus: string } | null>(null);
  const { enabled, tiles, displayStateFor, linkFor, centerId, pickerOpen } =
    inputs;

  useEffect(() => {
    if (!enabled) {
      lastSent.current = null; // the next enable publishes both, whatever they are
      return;
    }
    const t = setTimeout(() => {
      const workspaces = JSON.stringify(
        buildWorkspacesMessage(tiles, displayStateFor, linkFor, commandsFor),
      );
      const focus = JSON.stringify(
        buildFocusMessage({
          pickerOpen,
          centerId,
          surfaceFor: focusSurfaceFor,
          rightTabOf: rightTabFor,
          claudeskActive,
        }),
      );
      const prev = lastSent.current;
      lastSent.current = { workspaces, focus };
      if (prev?.workspaces !== workspaces) publish("workspaces", workspaces);
      if (prev?.focus !== focus) publish("focus", focus);
    }, PUBLISH_DEBOUNCE_MS);
    return () => clearTimeout(t);
  }, [
    enabled,
    tiles,
    displayStateFor,
    linkFor,
    centerId,
    pickerOpen,
    claudeskActive,
    storeVersion,
  ]);
}

function publish(kind: "workspaces" | "focus", json: string) {
  invoke("companion_publish", { kind, body: JSON.parse(json) }).catch((e) =>
    console.warn(`[claudesk] companion_publish ${kind} failed:`, e),
  );
}
