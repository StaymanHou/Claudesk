// M21 WP3 — the Phone sheet (arch/companion-link.md §G): the one surface for the companion link.
//
// Opened by ⌘⇧M, Claudesk → Pair Phone…, or the filmstrip's phone indicator. It renders the
// mode `phoneSheetMode` picks and re-decides nothing. Every action is one WP2 command; the
// backend's `companion-link-state` event (through App's `useCompanionLinkState`) is the only
// source of what is shown, apart from the QR this sheet asked for.
//
// ⚠️ The QR is an SVG rendered in Rust: the one-time code never sits in a frontend store.
// ⚠️ PORTALED to <body> inside the fixed `.picker-dialog-layer` (the NewProjectSheet /
// ConfirmModal-in-a-row precedent), and it takes focus on open so keys stop reaching the
// terminal underneath (a WKWebView button click does not move focus). Every close gives the
// focus back to what had it before (`restoreFocus`, the PickerOverlay precedent), so typing
// after ⌘⇧M → Done reaches the terminal again.
//
// ⚠️ It OWNS Esc through a WINDOW capture listener (`useEscCapture`), which runs before App's
// document-capture overlay handler: the sheet (z-index 60) can be opened on top of Settings, the
// dashboard or the invite, and App's `escDismissTarget` would otherwise close the layer BEHIND
// it and leave the sheet up (the M21 WP3 review CRITICAL). One Esc peels exactly one layer: a
// confirm open on the sheet is cancelled first, else the sheet closes.

import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ConfirmModal } from "../components/workspace/editor/ConfirmModal";
import { restoreFocus } from "../components/picker/PickerOverlay";
import { useEscCapture } from "../components/settings/useEscCapture";
import {
  companionLink,
  type LinkStateView,
  type NetworkView,
  type PairingQr,
} from "./linkState";
import { NetworksSection } from "./NetworksSection";
import { PairedAddressCode } from "./PairedAddressCode";
import {
  formatCountdown,
  formatPairedAt,
  networksSection,
  pairConfirmSpec,
  pendingPairLabel,
  phoneSheetMode,
  resetKeySpec,
  sheetErrors,
  shouldAutoOpenPairing,
  trustChangeNeedsNewCode,
  unpairSpec,
} from "./phoneSheetModel";

export interface PhoneSheetProps {
  /** The live link state (App's single `useCompanionLinkState`). */
  state: LinkStateView | null;
  /** Hide the sheet. The sheet itself tells the backend (`companion_pairing_close`). */
  onClose: () => void;
}

type Dialog = "unpair" | "reset" | null;

export function PhoneSheet({ state, onClose }: PhoneSheetProps) {
  const [qr, setQr] = useState<PairingQr | null>(null);
  const [deadline, setDeadline] = useState<number | null>(null);
  const [now, setNow] = useState(() => Date.now());
  // `companion_pairing_open` failed: shown only while the link is not listening (once the 5 s
  // tick binds a listener, the reason is stale and the backend's own `last_error` took over).
  const [openError, setOpenError] = useState<string | null>(null);
  // Any other command failed (Try again, Unpair, Reset, Confirm, the switch): shown until the
  // next action starts.
  const [actionError, setActionError] = useState<string | null>(null);
  const [dialog, setDialog] = useState<Dialog>(null);
  // What had focus BEFORE the sheet opened (normally the center-stage terminal or Prompt),
  // captured at the first render, before the sheet takes focus.
  const [prevFocus] = useState<Element | null>(() => document.activeElement);
  const sheetRef = useRef<HTMLDivElement>(null);
  const layerRef = useRef<HTMLDivElement>(null);
  const autoOpened = useRef(false);
  // The automatic open failed and no code has shown since: it is tried once more when a listener
  // appears (the effect below).
  const [autoOpenFailed, setAutoOpenFailed] = useState(false);
  const autoRetried = useRef(false);

  // The QR (or why there is none) from a `companion_pairing_open` answer. Applied only in a
  // promise callback: the auto-open effect below starts one, and a setState called
  // synchronously inside an effect is a cascading render (react-hooks lint).
  const applyQr = useCallback((next: PairingQr) => {
    setOpenError(null);
    setAutoOpenFailed(false);
    setQr(next);
    setDeadline(Date.now() + next.expires_in_secs * 1000);
    setNow(Date.now());
  }, []);
  const applyOpenError = useCallback((e: unknown) => {
    setQr(null);
    setDeadline(null);
    setOpenError(String(e));
  }, []);
  const showCode = useCallback(
    () => companionLink.pairingOpen().then(applyQr, applyOpenError),
    [applyQr, applyOpenError],
  );

  // Take focus on open, so keys stop reaching the terminal underneath. ⚠️ Unless a confirm on
  // top already took it: a child's effect runs BEFORE this one, so a pairing request pending
  // at open had its Cancel focused and this would steal it (found by the jsdom test).
  useEffect(() => {
    if (!layerRef.current?.contains(document.activeElement)) {
      sheetRef.current?.focus();
    }
  }, []);

  // Opening the sheet with no phone shows a fresh code by itself (arch §B), once per open.
  // ⚠️ Not latched while the key is unreadable: a sheet opened while the keychain is locked
  // shows a code once it unlocks (or after Reset), as its "starts by itself" note promises.
  useEffect(() => {
    if (state === null || autoOpened.current) return;
    if (state.key_problem !== null) return;
    autoOpened.current = true;
    if (!shouldAutoOpenPairing(state)) return;
    companionLink.pairingOpen().then(applyQr, (e) => {
      applyOpenError(e);
      setAutoOpenFailed(true);
    });
  }, [state, applyQr, applyOpenError]);

  // With the link off the backend knows no network yet, so without a tailnet that first open is
  // refused ("not listening") although a trusted Wi-Fi is about to be read and bound. Ask once
  // more when a listener is up: "shows a fresh code by itself" holds there too.
  useEffect(() => {
    if (!autoOpenFailed || autoRetried.current) return;
    if (!state?.listening || !shouldAutoOpenPairing(state)) return;
    autoRetried.current = true;
    void showCode();
  }, [autoOpenFailed, state, showCode]);

  // The countdown: a 1 s timer, never rAF (a hidden window gets none).
  useEffect(() => {
    if (deadline === null) return;
    const t = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(t);
  }, [deadline]);

  const close = useCallback(() => {
    void companionLink.pairingClose().catch(() => {});
    restoreFocus(prevFocus);
    onClose();
  }, [onClose, prevFocus]);

  /** Run one command, showing its failure in plain words (never an unhandled rejection). */
  const act = (p: () => Promise<unknown>) => {
    setActionError(null);
    p().catch((e) => setActionError(String(e)));
  };

  const pendingLabel = pendingPairLabel(state);
  const decidePairing = (c: "confirm" | "cancel") =>
    act(() =>
      (c === "confirm"
        ? companionLink.pairingConfirm()
        : companionLink.pairingCancel()
      ).then(() => {
        setQr(null);
        setDeadline(null);
      }),
    );

  // Esc: the confirm on top first (as its own Cancel), else the whole sheet. See the header.
  useEscCapture(true, () => {
    if (pendingLabel !== null) decidePairing("cancel");
    else if (dialog !== null) setDialog(null);
    else close();
  });

  const mode = phoneSheetMode(state);
  const errors = sheetErrors(
    state,
    state?.listening ? actionError : (openError ?? actionError),
  );
  const remaining = deadline === null ? 0 : (deadline - now) / 1000;
  const consumed = state?.pairing?.consumed ?? false;
  const expired =
    deadline !== null && (remaining <= 0 || (state?.pairing?.expired ?? false));
  const codeLive = qr !== null && !consumed && !expired;

  const networks = networksSection(state);
  // WP5: the Trust switch (no confirm). Changing the CURRENT network's trust while a code shows
  // makes its `lan=` stale, so a new code follows (`trustChangeNeedsNewCode`).
  const setTrust = (n: NetworkView, trusted: boolean) => {
    const isCurrent = state?.network?.id === n.id;
    act(() =>
      companionLink.networkTrust(n.id, trusted).then(() => {
        if (trustChangeNeedsNewCode(mode, codeLive, isCurrent)) {
          return showCode();
        }
      }),
    );
  };
  // "Trust until I leave": like Trust, a changed `lan=` makes a showing code stale.
  const trustUntilLeave = (n: NetworkView) =>
    act(() =>
      companionLink.networkTrustUntilLeave(n.id).then(() => {
        if (trustChangeNeedsNewCode(mode, codeLive, true)) return showCode();
      }),
    );
  const saveLabel = (n: NetworkView, label: string) => {
    if (label.trim() === n.label.trim()) return;
    act(() => companionLink.networkLabel(n.id, label));
  };

  const setEnabled = async (on: boolean) => {
    if (on && state?.paired_label === null) {
      await showCode(); // turns the link on and shows a code
      return;
    }
    setQr(null);
    setDeadline(null);
    act(() => companionLink.setEnabled(on));
  };

  const body = () => {
    switch (mode) {
      case "loading":
        return <p className="phone-sheet-note">Loading…</p>;
      case "key-waiting":
        return (
          <>
            <p
              className="phone-sheet-note"
              data-testid="phone-sheet-key-waiting"
            >
              Waiting for the keychain to unlock. The phone link starts by
              itself once it does.
            </p>
            <div className="phone-sheet-buttons">
              <button
                type="button"
                className="confirm-dialog-btn"
                data-testid="phone-sheet-reset-key"
                onClick={() => setDialog("reset")}
              >
                Reset link key
              </button>
            </div>
          </>
        );
      case "key-unreadable":
        return (
          <>
            <p
              className="phone-sheet-note"
              data-testid="phone-sheet-key-problem"
            >
              {state?.key_problem}
            </p>
            <div className="phone-sheet-buttons">
              <button
                type="button"
                className="confirm-dialog-btn"
                data-testid="phone-sheet-key-retry"
                onClick={() => act(companionLink.keyRetry)}
              >
                Try again
              </button>
              <button
                type="button"
                className="confirm-dialog-btn"
                data-testid="phone-sheet-reset-key"
                onClick={() => setDialog("reset")}
              >
                Reset link key
              </button>
            </div>
          </>
        );
      case "off":
        return (
          <p className="phone-sheet-note" data-testid="phone-sheet-off">
            The phone link is off. Nothing listens for a phone.
          </p>
        );
      case "paired":
        return (
          <>
            <p className="phone-sheet-paired" data-testid="phone-sheet-paired">
              <span className="phone-sheet-label">{state?.paired_label}</span>
              <span className="phone-sheet-note">
                {state?.connected ? "Connected" : "Not connected"}
                {formatPairedAt(state?.paired_at ?? null) !== null &&
                  ` · Paired ${formatPairedAt(state?.paired_at ?? null)}`}
              </span>
            </p>
            <PairedAddressCode state={state}>
              <button
                type="button"
                className="confirm-dialog-btn confirm-dialog-btn-danger"
                data-testid="phone-sheet-unpair"
                onClick={() => setDialog("unpair")}
              >
                Unpair
              </button>
            </PairedAddressCode>
          </>
        );
      case "unpaired":
        return (
          <div
            className="phone-sheet-pairing"
            data-testid="phone-sheet-unpaired"
          >
            {codeLive ? (
              <>
                <div
                  className="phone-sheet-qr"
                  data-testid="phone-sheet-qr"
                  // The SVG is built in Rust from a fixed template (rects + one path), no
                  // user text (`PairedAddressCode`'s is the same template).
                  dangerouslySetInnerHTML={{ __html: qr.svg }}
                />
                <p className="phone-sheet-note">
                  Scan with Claudesk Companion. Code expires in{" "}
                  <span data-testid="phone-sheet-countdown">
                    {formatCountdown(remaining)}
                  </span>
                </p>
                <p
                  className="phone-sheet-address"
                  data-testid="phone-sheet-address"
                >
                  {qr.addresses.join(" · ")}
                </p>
              </>
            ) : (
              <p className="phone-sheet-note" data-testid="phone-sheet-no-code">
                {consumed
                  ? "That code has been used. Show a new code to pair again."
                  : expired
                    ? "The code expired."
                    : "No pairing code is showing."}
              </p>
            )}
            {!codeLive && (
              <div className="phone-sheet-buttons">
                <button
                  type="button"
                  className="confirm-dialog-btn"
                  data-testid="phone-sheet-new-code"
                  onClick={() => void showCode()}
                >
                  New code
                </button>
              </div>
            )}
          </div>
        );
    }
  };

  return createPortal(
    <div
      ref={layerRef}
      className="picker-dialog-layer"
      data-testid="phone-sheet-layer"
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => {
        e.stopPropagation();
        if (e.target === e.currentTarget) close();
      }}
      onClick={(e) => e.stopPropagation()}
      // Esc never gets here: `useEscCapture` (window capture) took it. Other keys stop here so
      // nothing underneath (a picker row, a terminal) sees them.
      onKeyDown={(e) => e.stopPropagation()}
    >
      <div
        ref={sheetRef}
        className="phone-sheet"
        data-testid="phone-sheet"
        data-mode={mode}
        role="dialog"
        aria-modal="true"
        aria-label="Phone"
        tabIndex={-1}
      >
        <div className="phone-sheet-header">
          <p className="phone-sheet-title">Phone</p>
          <label className="phone-sheet-switch">
            <input
              type="checkbox"
              role="switch"
              data-testid="phone-sheet-switch"
              checked={state?.enabled ?? false}
              disabled={state === null}
              onChange={(e) => void setEnabled(e.target.checked)}
            />
            Phone link
          </label>
        </div>
        {body()}
        {networks !== null && (
          <NetworksSection
            networks={networks}
            onTrust={setTrust}
            onTrustUntilLeave={trustUntilLeave}
            onSaveLabel={saveLabel}
            onForget={(n) => act(() => companionLink.networkForget(n.id))}
          />
        )}
        {errors.map((err) => (
          <p
            key={err}
            className="phone-sheet-error"
            role="alert"
            data-testid="phone-sheet-error"
          >
            {err}
          </p>
        ))}
        <div className="phone-sheet-buttons">
          <button
            type="button"
            className="confirm-dialog-btn"
            data-testid="phone-sheet-close"
            onClick={close}
          >
            Done
          </button>
        </div>
      </div>
      {pendingLabel !== null && (
        <ConfirmModal
          spec={pairConfirmSpec(pendingLabel)}
          onChoose={decidePairing}
        />
      )}
      {dialog === "unpair" && state?.paired_label && (
        <ConfirmModal
          spec={unpairSpec(state.paired_label)}
          onChoose={(c) => {
            setDialog(null);
            if (c === "go") act(companionLink.unpair);
          }}
        />
      )}
      {dialog === "reset" && (
        <ConfirmModal
          spec={resetKeySpec()}
          onChoose={(c) => {
            setDialog(null);
            if (c === "go") act(companionLink.keyReset);
          }}
        />
      )}
    </div>,
    document.body,
  );
}
