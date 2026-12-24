// M21 WP3 — the Phone sheet's pure model (arch/companion-link.md §G): which state the sheet is
// in, and the confirm dialogs it raises. React-free, so the precedence is tested directly.

import type { ConfirmSpec } from "../components/workspace/editor/confirmDialog";
import type { LinkStateView, NetworkView } from "./linkState";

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

/**
 * WP5 — the Trusted networks section (arch §G), or `null` when it is absent. It shows only while
 * the link is on and the key is readable (the `paired` and `unpaired` modes): with the link off,
 * or the key unreadable, a Trust switch would be a dead control (Core Principle 7).
 */
export interface NetworksSection {
  /** The network the Mac is on now, or `null` ("Not on a local network": no switch). */
  current: NetworkView | null;
  /** Every other stored network, each with Trust + Forget. */
  others: NetworkView[];
  /** Whether this network carries a listener, in words; `null` when there is no network. */
  listening: string | null;
  /** The tailnet is missing while Wi-Fi carries the link: a note, not an error. */
  tailnetNote: string | null;
}

export const NOT_ON_A_NETWORK = "Not on a local network";
export const LISTENING_HERE = "Listening on this network";
export const NOT_LISTENING_HERE = "Not listening on this network";
export const TRUSTED_UNTIL_LEAVE = "Trusted until you leave this network";
export const TAILNET_MISSING_NOTE =
  "No tailnet address: the phone can reach Claudesk on this network only.";

export function networksSection(
  state: LinkStateView | null,
): NetworksSection | null {
  const mode = phoneSheetMode(state);
  if (state === null || (mode !== "paired" && mode !== "unpaired")) return null;
  return {
    current: state.network,
    others: state.networks,
    listening:
      state.network === null
        ? null
        : state.wifi_listening
          ? LISTENING_HERE
          : NOT_LISTENING_HERE,
    tailnetNote: state.tailnet_missing ? TAILNET_MISSING_NOTE : null,
  };
}

/**
 * The name field's length limit: Rust's `NETWORK_LABEL_MAX_CHARS` (`rustParity.test.ts`), which is
 * the real cap. `maxLength` counts UTF-16 units and Rust counts characters, so an emoji name stops
 * a little earlier here, never later.
 */
export const NETWORK_LABEL_MAX_CHARS = 64;

/** A network's name on the sheet: the operator's label, else its subnet. */
export function networkName(n: NetworkView): string {
  return n.label.trim() !== "" ? n.label : n.subnet;
}

/**
 * Does a Trust change make the QR on screen stale? A live code carries `lan=` only while the
 * Wi-Fi listener is up, so trusting or untrusting the CURRENT network while a code shows in the
 * unpaired sheet asks for a new one (the old code was never scanned). Another network's switch
 * changes no address, so it never does.
 */
export function trustChangeNeedsNewCode(
  mode: PhoneSheetMode,
  codeLive: boolean,
  isCurrent: boolean,
): boolean {
  return mode === "unpaired" && codeLive && isCurrent;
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
