// M20 WP2 — the new-project sheet (`arch/session-resumption.md` §S.1, §S.3).
//
// Open Folder… on a folder that is NOT in the list shows this before the first spawn: the row's
// spawn-time settings (agent, profile, model, drive mode) and Cancel / Open. It holds a DRAFT in
// React state and persists NOTHING itself: Open hands `sheetToInitial(…)` to the picker, which
// writes it once, with the insert (`add_project(path, initial)`).
//
// It renders exactly the lines `newProjectSheetLines` returns, in that order, and re-decides
// nothing. Every edit goes through `applySheetChange`, which clears what the edit hides.
//
// Keys: initial focus is on Open, so Enter opens on the defaults; Enter in the model field
// submits too (implicit form submission); Esc and a backdrop click cancel. Every pointer and key
// event stops here: a picker row or the overlay's own document-level Esc must never see them.
//
// ⚠️ PORTALED to <body> inside a fixed `.picker-dialog-layer` (the `ConfirmModal`-in-a-row
// precedent): rendered in place it would sit inside the picker's scroller.

import { useEffect, useRef, useState, type FormEvent } from "react";
import { createPortal } from "react-dom";
import { DRIVE_MODES, DRIVE_MODE_UNSET_PLACEHOLDER } from "../../cc/driveMode";
import type { DriveMode } from "../../cc/driveMode";
import { MODEL_UNSET_PLACEHOLDER } from "../../cc/modelOverride";
import { readAgent, toStored } from "../../state/agentCaps";
import { NO_TEXT_ASSIST } from "../noTextAssist";
import type { InitialSettings } from "./addProjectIpc";
import {
  applySheetChange,
  freshSheetDraft,
  newProjectSheetLines,
  sheetToInitial,
  type SheetContext,
  type SheetDraft,
  type SheetLineKind,
} from "./newProjectSheetLines";
import { DEFAULT_PROFILE_LABEL } from "./profileLine";
import { MODEL_HINTS_ID } from "./ProjectModelCell";

export interface NewProjectSheetProps {
  /** The picked folder's path. */
  path: string;
  /** The folder's name, as the row will show it. */
  name: string;
  ctx: SheetContext;
  onCancel: () => void;
  /**
   * Write the row and open it. Resolves to an error message to show (the sheet stays open), or
   * `null` on success (the picker then unmounts the sheet).
   */
  onSubmit: (initial: InitialSettings) => Promise<string | null>;
}

export function NewProjectSheet({
  path,
  name,
  ctx,
  onCancel,
  onSubmit,
}: NewProjectSheetProps) {
  const [draft, setDraft] = useState<SheetDraft>(freshSheetDraft);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const openRef = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    openRef.current?.focus();
  }, []);

  const lines = newProjectSheetLines(draft, ctx);
  const change = (c: Partial<SheetDraft>) =>
    setDraft((d) => applySheetChange(d, c, ctx));

  async function submit(e: FormEvent) {
    e.preventDefault();
    if (busy) return;
    setBusy(true);
    setError(null);
    const failed = await onSubmit(sheetToInitial(draft, lines));
    if (failed !== null) {
      setError(failed);
      setBusy(false);
    }
  }

  const field = (kind: SheetLineKind) => {
    switch (kind) {
      case "agent":
        return (
          <label key={kind} className="new-project-sheet-field">
            Agent
            <select
              data-testid="new-project-agent"
              value={readAgent(draft.agent)}
              onChange={(e) =>
                change({ agent: toStored(readAgent(e.target.value)) })
              }
            >
              {lines.agentOptions.map((o) => (
                <option key={o.agent} value={o.agent}>
                  {o.label}
                </option>
              ))}
            </select>
          </label>
        );
      case "profile":
        return (
          <label key={kind} className="new-project-sheet-field">
            Profile
            <select
              data-testid="new-project-profile"
              value={draft.profile ?? ""}
              onChange={(e) =>
                change({
                  profile: e.target.value === "" ? null : e.target.value,
                })
              }
            >
              <option value="">{DEFAULT_PROFILE_LABEL}</option>
              {lines.profileNames.map((n) => (
                <option key={n} value={n}>
                  {n}
                </option>
              ))}
            </select>
          </label>
        );
      case "model":
        return (
          <label key={kind} className="new-project-sheet-field">
            Model
            <input
              type="text"
              data-testid="new-project-model"
              {...NO_TEXT_ASSIST}
              list={MODEL_HINTS_ID}
              placeholder={MODEL_UNSET_PLACEHOLDER}
              value={draft.model}
              onChange={(e) => change({ model: e.target.value })}
            />
          </label>
        );
      case "driveMode":
        return (
          <label key={kind} className="new-project-sheet-field">
            Drive mode
            <select
              data-testid="new-project-drive-mode"
              value={draft.driveMode ?? ""}
              onChange={(e) =>
                change({
                  driveMode:
                    e.target.value === ""
                      ? null
                      : (e.target.value as DriveMode),
                })
              }
            >
              <option value="">{DRIVE_MODE_UNSET_PLACEHOLDER}</option>
              {DRIVE_MODES.map((m) => (
                <option key={m} value={m}>
                  {m}
                </option>
              ))}
            </select>
          </label>
        );
    }
  };

  return createPortal(
    <div
      className="picker-dialog-layer"
      data-testid="new-project-layer"
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget && !busy) onCancel();
      }}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "Escape") {
          e.preventDefault();
          if (!busy) onCancel();
        }
      }}
    >
      <form
        className="new-project-sheet"
        data-testid="new-project-sheet"
        role="dialog"
        aria-modal="true"
        aria-label={`Open ${name}`}
        onSubmit={(e) => void submit(e)}
      >
        <p className="new-project-sheet-title">Open {name}</p>
        <p className="new-project-sheet-path" title={path}>
          {path}
        </p>
        {lines.order.map(field)}
        {error !== null && (
          <p
            className="new-project-sheet-error"
            role="alert"
            data-testid="new-project-error"
          >
            {error}
          </p>
        )}
        <div className="new-project-sheet-buttons">
          <button
            type="button"
            className="confirm-dialog-btn"
            data-testid="new-project-cancel"
            disabled={busy}
            onClick={onCancel}
          >
            Cancel
          </button>
          <button
            ref={openRef}
            type="submit"
            className="confirm-dialog-btn confirm-dialog-btn-primary"
            data-testid="new-project-open"
            disabled={busy}
          >
            Open
          </button>
        </div>
      </form>
    </div>,
    document.body,
  );
}
