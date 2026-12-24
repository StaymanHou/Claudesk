// paydown-2026-12-24 WP8 (R3) — a notice for each failure that leaves the status dots dark: a hook
// Claudesk could not register, or a hook socket it could not open (Rust `channel_problems`).
//
// ⚠️ These fail while the app starts, before this webview listens, so the list is READ on mount
// and the event is only for a later one. The backend's list only grows, so the longer of the two
// answers is the newer one, whichever arrives first.

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export const PROBLEMS_EVENT = "status-channel-problems";

/** This run's failures the operator has not dismissed. */
function useStatusChannelProblems() {
  const [problems, setProblems] = useState<string[]>([]);
  const [dismissed, setDismissed] = useState<string[]>([]);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const take = (next: unknown) => {
      if (cancelled || !Array.isArray(next)) return;
      setProblems((prev) =>
        next.length > prev.length ? (next as string[]) : prev,
      );
    };
    void listen<string[]>(PROBLEMS_EVENT, (e) => take(e.payload)).then((un) => {
      if (cancelled) un();
      else unlisten = un;
    });
    invoke<string[]>("status_channel_problems").then(take, (e) =>
      console.warn("[claudesk] status_channel_problems failed:", e),
    );
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  return {
    shown: problems.filter((p) => !dismissed.includes(p)),
    dismiss: (p: string) => setDismissed((d) => [...d, p]),
  };
}

export function StatusChannelNotice() {
  const { shown, dismiss } = useStatusChannelProblems();
  return shown.map((problem) => (
    <div
      key={problem}
      className="app-toast"
      role="alert"
      data-testid="status-channel-notice"
    >
      <span>
        Some status dots may stay grey: {problem}. Fix it, then restart
        Claudesk.
      </span>
      <button
        type="button"
        className="workspace-inject-toast-dismiss"
        aria-label="Dismiss"
        title="Dismiss"
        onClick={() => dismiss(problem)}
      >
        ×
      </button>
    </div>
  ));
}
