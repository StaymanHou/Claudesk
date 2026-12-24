// The paired sheet's "Show address code": a QR with the Mac's current address and no pairing code,
// for a paired phone on a network that blocks multicast DNS (arch/companion-link.md §G).
//
// It refetches on every link-state event while it shows, because Rust emits one whenever either
// listener's address changes. ⚠️ `companion_address_code` must therefore never emit one itself.

import { useEffect, useState, type ReactNode } from "react";
import { companionLink, type AddressQr, type LinkStateView } from "./linkState";

export function PairedAddressCode({
  state,
  children,
}: {
  state: LinkStateView | null;
  /** The other buttons of the paired sheet's row. */
  children: ReactNode;
}) {
  const [shown, setShown] = useState(false);
  const [qr, setQr] = useState<AddressQr | null>(null);
  const [error, setError] = useState<string | null>(null);
  // With nothing listening there is no address: no button and no code. The choice is kept, so
  // the code returns when a listener does (the Mac moving between networks).
  const listening = state?.listening ?? false;
  const live = shown && listening;

  useEffect(() => {
    if (!live) return;
    let stale = false;
    companionLink.addressCode().then(
      (next) => {
        if (stale) return;
        setQr(next);
        setError(null);
      },
      (e) => {
        if (stale) return;
        setQr(null);
        setError(String(e));
      },
    );
    return () => {
      stale = true;
    };
  }, [live, state]);

  return (
    <>
      {live && qr !== null && (
        <div
          className="phone-sheet-pairing"
          data-testid="phone-sheet-address-code"
        >
          <div
            className="phone-sheet-qr"
            data-testid="phone-sheet-address-qr"
            // Built in Rust from the same fixed template as the pairing QR, no user text.
            dangerouslySetInnerHTML={{ __html: qr.svg }}
          />
          <p className="phone-sheet-note">
            Scan with the paired phone if it cannot find this Mac. It holds only
            the address below and does not pair a new phone.
          </p>
          <p className="phone-sheet-address" data-testid="phone-sheet-address">
            {qr.addresses.join(" · ")}
          </p>
        </div>
      )}
      {live && error !== null && (
        <p className="phone-sheet-note" data-testid="phone-sheet-address-error">
          {error}
        </p>
      )}
      <div className="phone-sheet-buttons">
        {listening && (
          <button
            type="button"
            className="confirm-dialog-btn"
            data-testid="phone-sheet-address-toggle"
            onClick={() => setShown(!shown)}
          >
            {shown ? "Hide address code" : "Show address code"}
          </button>
        )}
        {children}
      </div>
    </>
  );
}
