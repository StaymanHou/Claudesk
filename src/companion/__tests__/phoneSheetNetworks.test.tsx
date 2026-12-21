// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { PhoneSheet } from "../PhoneSheet";
import type { LinkStateView, NetworkView, PairingQr } from "../linkState";
import {
  LISTENING_HERE,
  NOT_LISTENING_HERE,
  NOT_ON_A_NETWORK,
  TAILNET_MISSING_NOTE,
  TRUSTED_UNTIL_LEAVE,
  networksSection,
  trustChangeNeedsNewCode,
} from "../phoneSheetModel";
import {
  calls,
  mountLive,
  settle,
  teardownLive,
} from "../../components/picker/__tests__/livePicker";

// M21 WP5 — the Phone sheet's Trusted networks section (arch/companion-link.md §G), mounted live
// (real component, real clicks, mocked IPC). ⚠️ No real address, MAC, hash or network name:
// placeholders only (public repo).

afterEach(teardownLive);

const HOME: NetworkView = {
  id: "a".repeat(64),
  label: "",
  subnet: "192.0.2.0/24",
  trusted: false,
  stored: false,
  temporary: false,
};
const CAFE: NetworkView = {
  id: "b".repeat(64),
  label: "placeholder-cafe",
  subnet: "198.51.100.0/24",
  trusted: true,
  stored: true,
  temporary: false,
};

const base: LinkStateView = {
  enabled: true,
  paired_label: null,
  paired_at: null,
  connected: false,
  listening: true,
  key_problem: null,
  key_waiting_for_unlock: false,
  last_error: null,
  persist_error: null,
  reset_reason: null,
  sheet_open: true,
  pairing: null,
  wifi_listening: false,
  tailnet_missing: false,
  network: HOME,
  networks: [CAFE],
};
const paired: LinkStateView = {
  ...base,
  paired_label: "placeholder-phone",
  paired_at: 1,
};

const QR: PairingQr = {
  svg: '<svg xmlns="http://www.w3.org/2000/svg" data-qr="yes"><rect/></svg>',
  expires_in_secs: 120,
  addresses: ["<tailnet-host>:47824", "<wifi-host>:47824"],
};

const q = <T extends Element = HTMLElement>(id: string) =>
  document.querySelector<T>(`[data-testid="${id}"]`);
const all = (id: string) => [
  ...document.querySelectorAll<HTMLElement>(`[data-testid="${id}"]`),
];
const callsOf = (cmd: string) => calls.filter((c) => c.cmd === cmd);

async function mount(state: LinkStateView) {
  await mountLive(<PhoneSheet state={state} onClose={vi.fn()} />, (cmd) =>
    cmd === "companion_pairing_open" ? QR : base,
  );
}

async function click(el: HTMLElement) {
  await act(async () => el.click());
  await settle();
}

describe("the Trusted networks section", () => {
  it("shows in the paired and unpaired sheets only (no dead Trust switch when off or keyless)", async () => {
    for (const [state, present] of [
      [paired, true],
      [base, true],
      [{ ...paired, enabled: false, listening: false }, false],
      [
        { ...paired, key_problem: "Claudesk could not read the link key (x)." },
        false,
      ],
      [
        {
          ...paired,
          key_problem: "Claudesk could not read the link key (locked).",
          key_waiting_for_unlock: true,
        },
        false,
      ],
    ] as const) {
      await mount(state);
      expect(q("phone-sheet-networks") !== null, JSON.stringify(state)).toBe(
        present,
      );
      // The rendered section is exactly what the model says.
      expect(networksSection(state) !== null).toBe(present);
      await teardownLive();
    }
  });

  it("this network: its subnet as the name, Trust off, not listening; Trust calls the command with its id", async () => {
    await mount(paired);
    const cur = q("phone-sheet-network-current")!;
    expect(cur.textContent).toContain("This network");
    expect(q<HTMLInputElement>("phone-sheet-network-label")!.placeholder).toBe(
      "192.0.2.0/24",
    );
    const sw = q<HTMLInputElement>("phone-sheet-network-trust")!;
    expect(sw.checked).toBe(false);
    expect(q("phone-sheet-network-listening")!.textContent).toBe(
      NOT_LISTENING_HERE,
    );
    await click(sw);
    expect(callsOf("companion_network_trust").map((c) => c.args)).toEqual([
      { id: HOME.id, trusted: true },
    ]);
  });

  it("a trusted, listening network says so and untrusting calls the command", async () => {
    await mount({
      ...paired,
      network: { ...HOME, trusted: true, label: "placeholder-home" },
      wifi_listening: true,
    });
    expect(q("phone-sheet-network-listening")!.textContent).toBe(
      LISTENING_HERE,
    );
    expect(q<HTMLInputElement>("phone-sheet-network-label")!.value).toBe(
      "placeholder-home",
    );
    await click(q("phone-sheet-network-trust")!);
    expect(callsOf("companion_network_trust").map((c) => c.args)).toEqual([
      { id: HOME.id, trusted: false },
    ]);
  });

  it("this network gets Forget once it is stored (trusted or named), not before", async () => {
    await mount(paired); // visited only: nothing to forget
    expect(q("phone-sheet-network-current-forget")).toBeNull();
    await teardownLive();
    await mount({
      ...paired,
      network: { ...HOME, stored: true, label: "placeholder-home" },
    });
    await click(q("phone-sheet-network-current-forget")!);
    expect(callsOf("companion_network_forget").map((c) => c.args)).toEqual([
      { id: HOME.id },
    ]);
  });

  it("Trust until I leave: offered only on an unsaved, untrusted network; calls the command with its id", async () => {
    await mount(paired);
    expect(q("phone-sheet-network-temporary")).toBeNull();
    await click(q("phone-sheet-network-trust-temp")!);
    expect(
      callsOf("companion_network_trust_until_leave").map((c) => c.args),
    ).toEqual([{ id: HOME.id }]);
    // Not offered once saved (Forget is there instead) or already trusted.
    for (const network of [
      { ...HOME, stored: true },
      { ...HOME, trusted: true, stored: true },
    ]) {
      await teardownLive();
      await mount({ ...paired, network });
      expect(q("phone-sheet-network-trust-temp")).toBeNull();
    }
  });

  it("while trusted for now: says until you leave, the switch is on; Keep saves it, unticking ends it", async () => {
    await mount({
      ...paired,
      network: { ...HOME, trusted: true, temporary: true },
      wifi_listening: true,
    });
    expect(q("phone-sheet-network-temporary")!.textContent).toBe(
      TRUSTED_UNTIL_LEAVE,
    );
    expect(q<HTMLInputElement>("phone-sheet-network-trust")!.checked).toBe(
      true,
    );
    expect(q("phone-sheet-network-trust-temp")).toBeNull();
    expect(q("phone-sheet-network-current-forget")).toBeNull();
    await click(q("phone-sheet-network-keep")!);
    await click(q("phone-sheet-network-trust")!);
    expect(callsOf("companion_network_trust").map((c) => c.args)).toEqual([
      { id: HOME.id, trusted: true },
      { id: HOME.id, trusted: false },
    ]);
  });

  it("Trust until I leave while a code shows asks for a new code (its lan= changes)", async () => {
    await mount(base); // unpaired: a code shows by itself
    expect(callsOf("companion_pairing_open")).toHaveLength(1);
    await click(q("phone-sheet-network-trust-temp")!);
    expect(callsOf("companion_pairing_open")).toHaveLength(2);
  });

  it("no local network: says so, with no switch and no label field", async () => {
    await mount({ ...paired, network: null });
    expect(q("phone-sheet-no-network")!.textContent).toBe(NOT_ON_A_NETWORK);
    expect(q("phone-sheet-network-trust")).toBeNull();
    expect(q("phone-sheet-network-label")).toBeNull();
    expect(q("phone-sheet-network-listening")).toBeNull();
  });

  it("other networks: each by label (else subnet) with its own Trust and Forget", async () => {
    const unnamed: NetworkView = {
      ...CAFE,
      id: "c".repeat(64),
      label: "",
      trusted: false,
    };
    await mount({ ...paired, networks: [CAFE, unnamed] });
    const rows = all("phone-sheet-network-other");
    expect(rows.map((r) => r.dataset.networkId)).toEqual([CAFE.id, unnamed.id]);
    expect(rows[0].textContent).toContain("placeholder-cafe");
    expect(rows[1].textContent).toContain("198.51.100.0/24");
    const trust = (r: HTMLElement) =>
      r.querySelector<HTMLInputElement>(
        '[data-testid="phone-sheet-network-other-trust"]',
      )!;
    expect([trust(rows[0]).checked, trust(rows[1]).checked]).toEqual([
      true,
      false,
    ]);
    await click(trust(rows[1]));
    await click(
      rows[0].querySelector<HTMLElement>(
        '[data-testid="phone-sheet-network-forget"]',
      )!,
    );
    expect(callsOf("companion_network_trust").map((c) => c.args)).toEqual([
      { id: unnamed.id, trusted: true },
    ]);
    expect(callsOf("companion_network_forget").map((c) => c.args)).toEqual([
      { id: CAFE.id },
    ]);
  });

  it("the label saves on Enter, and an unchanged label saves nothing", async () => {
    await mount(paired);
    const input = q<HTMLInputElement>("phone-sheet-network-label")!;
    await act(async () => {
      input.focus();
      input.blur(); // unchanged ("")
    });
    await settle();
    expect(callsOf("companion_network_label")).toEqual([]);
    await act(async () => {
      input.focus();
      input.value = "placeholder-home";
      input.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Enter", bubbles: true }),
      );
    });
    await settle();
    expect(callsOf("companion_network_label").map((c) => c.args)).toEqual([
      { id: HOME.id, label: "placeholder-home" },
    ]);
  });

  it("the tailnet-missing note shows only when Wi-Fi carries the link alone", async () => {
    await mount(paired);
    expect(q("phone-sheet-tailnet-note")).toBeNull();
    await teardownLive();
    await mount({ ...paired, tailnet_missing: true, wifi_listening: true });
    expect(q("phone-sheet-tailnet-note")!.textContent).toBe(
      TAILNET_MISSING_NOTE,
    );
  });

  it("the QR's address line lists every address it carries", async () => {
    await mount(base);
    expect(q("phone-sheet-address")!.textContent).toBe(
      "<tailnet-host>:47824 · <wifi-host>:47824",
    );
  });

  it("trusting THIS network while a code shows asks for a new code (the old one's lan= is stale); another network's switch does not", async () => {
    await mount(base); // unpaired: a code shows by itself
    expect(callsOf("companion_pairing_open")).toHaveLength(1);
    await click(q("phone-sheet-network-trust")!);
    expect(callsOf("companion_network_trust")).toHaveLength(1);
    expect(callsOf("companion_pairing_open")).toHaveLength(2);
    const other = all(
      "phone-sheet-network-other",
    )[0].querySelector<HTMLElement>(
      '[data-testid="phone-sheet-network-other-trust"]',
    )!;
    await click(other);
    expect(callsOf("companion_network_trust")).toHaveLength(2);
    expect(callsOf("companion_pairing_open")).toHaveLength(2);
  });

  it("the new-code rule, as a table", () => {
    // (mode, code live, current network) -> new code
    expect(trustChangeNeedsNewCode("unpaired", true, true)).toBe(true);
    expect(trustChangeNeedsNewCode("unpaired", true, false)).toBe(false);
    expect(trustChangeNeedsNewCode("unpaired", false, true)).toBe(false);
    expect(trustChangeNeedsNewCode("paired", true, true)).toBe(false);
  });
});
