// M21 WP3 — the companion link as the webview sees it (arch/companion-link.md §G).
//
// The shapes mirror the Rust `LinkStateView` / `PairingQr` (src-tauri/src/companion_link/), the
// commands are the WP2 Tauri surface. ⚠️ The pairing code never reaches this module: the QR
// arrives as an SVG rendered in Rust (`PairingQr.svg`).

import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export interface PairingStateView {
  /** A pair attempt already used this code ("a pairing attempt failed, new code"). */
  consumed: boolean;
  expired: boolean;
  /** The phone waiting for Confirm / Cancel. */
  pending_label: string | null;
  expires_in_secs: number;
}

/**
 * A local network as the sheet shows it (WP5). `id` is the gateway MAC's hash: handed back to
 * the commands, never shown. No address and no MAC reach the webview.
 */
export interface NetworkView {
  id: string;
  /** The operator's name for it; `""` = show the subnet. */
  label: string;
  /** `a.b.c.d/len`. */
  subnet: string;
  trusted: boolean;
  /** Stored (trusted or named once), so it can be forgotten. Always true for other networks. */
  stored: boolean;
  /** Trusted "until I leave": not stored, ends when the Mac leaves this network. */
  temporary: boolean;
}

export interface LinkStateView {
  enabled: boolean;
  paired_label: string | null;
  /** Unix seconds. */
  paired_at: number | null;
  connected: boolean;
  /** Any listener is up (tailnet or trusted Wi-Fi). */
  listening: boolean;
  /** WP5: the trusted-Wi-Fi listener is up. */
  wifi_listening: boolean;
  /** WP5: no tailnet address while Wi-Fi carries the link (a note, not an error). */
  tailnet_missing: boolean;
  /** WP5: the network the Mac is on now; `null` = none (or the link is off). */
  network: NetworkView | null;
  /** WP5: every other stored network (trusted or labelled once). */
  networks: NetworkView[];
  /** "Claudesk could not read the link key (…)." — `null` when the key is fine. */
  key_problem: string | null;
  key_waiting_for_unlock: boolean;
  /** The bind decision's error (port taken, no tailnet address). */
  last_error: string | null;
  /** A failed `link.json` write, shown until a later write succeeds. */
  persist_error: string | null;
  /** Why `link.json` was reset (corrupt / unknown version). */
  reset_reason: string | null;
  sheet_open: boolean;
  pairing: PairingStateView | null;
}

export interface PairingQr {
  svg: string;
  expires_in_secs: number;
  /** Every `host:port` the QR carries (tailnet first, then trusted Wi-Fi), shown under it. */
  addresses: string[];
  /** Dev identity only: the URI itself, for the stand-in phone. */
  dev_uri?: string;
}

/** The address-only code (`companion_address_code`): the pairing QR without its one-time code. */
export type AddressQr = Omit<PairingQr, "expires_in_secs">;

/** Emitted by Rust whenever anything the Phone sheet shows changed. */
export const LINK_STATE_EVENT = "companion-link-state";

/** The commands, one wrapper each (names as registered in `lib.rs`). */
export const companionLink = {
  state: () => invoke<LinkStateView>("companion_link_state"),
  setEnabled: (enabled: boolean) =>
    invoke<LinkStateView>("companion_set_enabled", { enabled }),
  /** Turns the link on, shows a fresh code. Rejects with a plain-words reason. */
  pairingOpen: () => invoke<PairingQr>("companion_pairing_open"),
  /** The current address for the phone already paired. Read-only: opens no pairing window. */
  addressCode: () => invoke<AddressQr>("companion_address_code"),
  pairingConfirm: () => invoke<boolean>("companion_pairing_confirm"),
  pairingCancel: () => invoke<boolean>("companion_pairing_cancel"),
  pairingClose: () => invoke<LinkStateView>("companion_pairing_close"),
  unpair: () => invoke<LinkStateView>("companion_unpair"),
  keyRetry: () => invoke<LinkStateView>("companion_key_retry"),
  keyReset: () => invoke<LinkStateView>("companion_key_reset"),
  /** WP5: the Trust switch (no confirm). Rejects for an id no longer known. */
  networkTrust: (id: string, trusted: boolean) =>
    invoke<LinkStateView>("companion_network_trust", { id, trusted }),
  /** WP5: "Trust until I leave" — the current network, nothing stored. */
  networkTrustUntilLeave: (id: string) =>
    invoke<LinkStateView>("companion_network_trust_until_leave", { id }),
  /** WP5: the label field (trimmed and capped at 64 characters in Rust). */
  networkLabel: (id: string, label: string) =>
    invoke<LinkStateView>("companion_network_label", { id, label }),
  /** WP5: Forget (no confirm). */
  networkForget: (id: string) =>
    invoke<LinkStateView>("companion_network_forget", { id }),
};

/**
 * The live link state: seeded from `companion_link_state`, then every
 * `companion-link-state` event. `null` until the first answer. Mounted ONCE, at app level
 * (the filmstrip indicator and the Phone sheet both read it from App).
 */
export function useCompanionLinkState(): LinkStateView | null {
  const [state, setState] = useState<LinkStateView | null>(null);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    void listen<LinkStateView>(LINK_STATE_EVENT, (e) => {
      if (!cancelled) setState(e.payload);
    }).then((u) => {
      if (cancelled) u();
      else unlisten = u;
    });
    companionLink
      .state()
      .then((s) => {
        if (!cancelled) setState((prev) => prev ?? s);
      })
      .catch(() => {
        /* no link state (e.g. the module did not start): the indicator stays absent */
      });
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);
  return state;
}
