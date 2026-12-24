// M21 WP5 — the Phone sheet's "Trusted networks" section (arch/companion-link.md §G). It renders
// the model `networksSection` built and re-decides nothing; every action is the sheet's.

import { NO_TEXT_ASSIST } from "../components/noTextAssist";
import type { NetworkView } from "./linkState";
import {
  NETWORK_LABEL_MAX_CHARS,
  NOT_ON_A_NETWORK,
  TRUSTED_UNTIL_LEAVE,
  networkName,
  type NetworksSection as NetworksModel,
} from "./phoneSheetModel";

export interface NetworksSectionProps {
  networks: NetworksModel;
  onTrust: (n: NetworkView, trusted: boolean) => void;
  onTrustUntilLeave: (n: NetworkView) => void;
  onSaveLabel: (n: NetworkView, label: string) => void;
  onForget: (n: NetworkView) => void;
}

export function NetworksSection({
  networks,
  onTrust,
  onTrustUntilLeave,
  onSaveLabel,
  onForget,
}: NetworksSectionProps) {
  const { current, others, listening, tailnetNote } = networks;
  return (
    <section
      className="phone-sheet-networks"
      data-testid="phone-sheet-networks"
      aria-label="Trusted networks"
    >
      <p className="phone-sheet-section-title">Trusted networks</p>
      {current === null ? (
        <p className="phone-sheet-note" data-testid="phone-sheet-no-network">
          {NOT_ON_A_NETWORK}
        </p>
      ) : (
        <div
          className="phone-sheet-network"
          data-testid="phone-sheet-network-current"
          data-network-id={current.id}
        >
          <div className="phone-sheet-network-row">
            <span className="phone-sheet-network-kind">This network</span>
            <TrustSwitch
              testId="phone-sheet-network-trust"
              network={current}
              onTrust={onTrust}
            />
          </div>
          <input
            // Re-seeded whenever the stored label changes (an uncontrolled field, saved on
            // blur / Enter).
            key={`${current.id}:${current.label}`}
            className="phone-sheet-network-label"
            data-testid="phone-sheet-network-label"
            type="text"
            {...NO_TEXT_ASSIST}
            maxLength={NETWORK_LABEL_MAX_CHARS}
            aria-label="Network name"
            placeholder={current.subnet}
            defaultValue={current.label}
            onBlur={(e) => onSaveLabel(current, e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") e.currentTarget.blur();
            }}
          />
          <div className="phone-sheet-network-row">
            <p
              className="phone-sheet-note phone-sheet-network-name"
              data-testid="phone-sheet-network-listening"
            >
              {listening}
            </p>
            {current.stored && (
              // Storing it (Trust or a name) pairs with un-storing it, also while you are on it
              // (WP5 verify-human; `[PRIOR: paired-actions-need-paired-affordances]`).
              <SheetButton
                testId="phone-sheet-network-current-forget"
                label="Forget"
                onClick={() => onForget(current)}
              />
            )}
            {!current.stored && !current.trusted && (
              // WP5 (operator): trust it for now, storing nothing; it ends when the Mac leaves
              // this network, so a one-off (a hotspot) leaves no row to Forget.
              <SheetButton
                testId="phone-sheet-network-trust-temp"
                label="Trust until I leave"
                onClick={() => onTrustUntilLeave(current)}
              />
            )}
          </div>
          {current.temporary && (
            <div className="phone-sheet-network-row">
              <p
                className="phone-sheet-note phone-sheet-network-name"
                data-testid="phone-sheet-network-temporary"
              >
                {TRUSTED_UNTIL_LEAVE}
              </p>
              <SheetButton
                testId="phone-sheet-network-keep"
                label="Keep"
                onClick={() => onTrust(current, true)}
              />
            </div>
          )}
        </div>
      )}
      {others.map((n) => (
        <div
          key={n.id}
          className="phone-sheet-network-row"
          data-testid="phone-sheet-network-other"
          data-network-id={n.id}
        >
          <span className="phone-sheet-network-name">{networkName(n)}</span>
          <TrustSwitch
            testId="phone-sheet-network-other-trust"
            network={n}
            onTrust={onTrust}
          />
          <SheetButton
            testId="phone-sheet-network-forget"
            label="Forget"
            onClick={() => onForget(n)}
          />
        </div>
      ))}
      {tailnetNote !== null && (
        <p className="phone-sheet-note" data-testid="phone-sheet-tailnet-note">
          {tailnetNote}
        </p>
      )}
    </section>
  );
}

function TrustSwitch({
  testId,
  network,
  onTrust,
}: {
  testId: string;
  network: NetworkView;
  onTrust: (n: NetworkView, trusted: boolean) => void;
}) {
  return (
    <label className="phone-sheet-switch">
      <input
        type="checkbox"
        role="switch"
        data-testid={testId}
        checked={network.trusted}
        onChange={(e) => onTrust(network, e.target.checked)}
      />
      Trust
    </label>
  );
}

function SheetButton({
  testId,
  label,
  onClick,
}: {
  testId: string;
  label: string;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      className="confirm-dialog-btn"
      data-testid={testId}
      onClick={onClick}
    >
      {label}
    </button>
  );
}
