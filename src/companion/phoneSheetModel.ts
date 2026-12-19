// M21 WP3 — the Phone sheet's pure model (arch/companion-link.md §G): which state the sheet is
// in, and the confirm dialogs it raises. React-free, so the precedence is tested directly.

import type { ConfirmSpec } from "../components/workspace/editor/confirmDialog";
import type { LinkStateView } from "./linkState";

/**
 * What the sheet's body shows. Precedence, first match wins:
 *  1. no state yet → `loading`
 *  2. the key cannot be read → `key-waiting` (a locked keychain, retried by itself) or
 *     `key-unreadable`; neither shows the QR or the paired details (§G)
 *  3. the link is off → `off`
 *  4. a phone is paired → `paired`
 *  5. otherwise → `unpaired` (the QR)
 *
 * The pairing confirm ("Pair this phone?") is not a mode: it is a modal over the body, raised
 * by {@link pendingPairLabel}.
 */
export type PhoneSheetMode =
  | "loading"
  | "key-waiting"
  | "key-unreadable"
  | "off"
  | "paired"
  | "unpaired";

export function phoneSheetMode(state: LinkStateView | null): PhoneSheetMode {
  if (state === null) return "loading";
  if (state.key_problem !== null) {
    return state.key_waiting_for_unlock ? "key-waiting" : "key-unreadable";
  }
  if (!state.enabled) return "off";
  if (state.paired_label !== null) return "paired";
  return "unpaired";
}

/** The label of the phone waiting for Confirm / Cancel, or `null`. */
export function pendingPairLabel(state: LinkStateView | null): string | null {
  return state?.pairing?.pending_label ?? null;
}

/**
 * Should opening the sheet show a fresh code by itself? Only when there is no phone and the key
 * is not known to be unreadable (arch §B: "Opening Pair Phone… turns the link on"). A paired
 * link is left as it is: opening the sheet to look must not open an unpinned window.
 */
export function shouldAutoOpenPairing(state: LinkStateView): boolean {
  return state.paired_label === null && state.key_problem === null;
}

/** Every error the sheet shows, in plain words, de-duplicated, in a fixed order. */
export function sheetErrors(
  state: LinkStateView | null,
  openError: string | null,
): string[] {
  const out: string[] = [];
  const add = (s: string | null | undefined) => {
    if (s && !out.includes(s)) out.push(s);
  };
  add(state?.persist_error);
  add(state?.last_error);
  add(openError);
  if (state?.reset_reason) add(state.reset_reason);
  return out;
}

/** `m:ss` for the code's countdown. */
export function formatCountdown(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

/** The paired date, as the sheet shows it ("Paired 18 Dec 2026"). */
export function formatPairedAt(unixSecs: number | null): string | null {
  if (unixSecs === null) return null;
  const d = new Date(unixSecs * 1000);
  if (Number.isNaN(d.getTime())) return null;
  return d.toLocaleDateString(undefined, {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

export type PairChoice = "confirm" | "cancel";
export type LossChoice = "go" | "cancel";

/**
 * "Pair this phone? <label>". Neither button is `primary`, so `ConfirmModal` focuses the FIRST
 * one, Cancel (§G: Cancel focused): a stray Enter declines.
 */
export function pairConfirmSpec(label: string): ConfirmSpec<PairChoice> {
  return {
    title: "Pair this phone?",
    message: `“${label}” wants to pair with Claudesk. Once paired it can see your workspaces.`,
    buttons: [
      { id: "pair-cancel", label: "Cancel", value: "cancel" },
      { id: "pair-confirm", label: "Pair", value: "confirm" },
    ],
    escValue: "cancel",
  };
}

/** Unpair confirms first, naming the loss (`[PRIOR: confirm-before-an-irreversible-loss]`). */
export function unpairSpec(label: string): ConfirmSpec<LossChoice> {
  return {
    title: "Unpair this phone?",
    message: `“${label}” will be disconnected. To use it again it must scan a new pairing code.`,
    buttons: [
      { id: "unpair-cancel", label: "Cancel", value: "cancel" },
      { id: "unpair-go", label: "Unpair", value: "go", variant: "danger" },
    ],
    escValue: "cancel",
  };
}

/** Reset link key confirms first, naming that the phone must pair again. */
export function resetKeySpec(): ConfirmSpec<LossChoice> {
  return {
    title: "Reset the link key?",
    message:
      "Claudesk makes a new link key. Any paired phone will need to pair again with a new code.",
    buttons: [
      { id: "reset-cancel", label: "Cancel", value: "cancel" },
      {
        id: "reset-go",
        label: "Reset link key",
        value: "go",
        variant: "danger",
      },
    ],
    escValue: "cancel",
  };
}
