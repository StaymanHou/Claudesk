// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act } from "react";
import { PhoneSheet } from "../PhoneSheet";
import {
  useCompanionLinkState,
  LINK_STATE_EVENT,
  type AddressQr,
  type LinkStateView,
} from "../linkState";
import { emit } from "@tauri-apps/api/event";
import {
  calls,
  mountLive,
  settle,
  teardownLive,
} from "../../components/picker/__tests__/livePicker";

// The paired sheet's address-only code, mounted live under the real `useCompanionLinkState`, so
// an address change arrives the way Rust sends it. Placeholders only (public repo).

afterEach(teardownLive);

const paired: LinkStateView = {
  enabled: true,
  paired_label: "placeholder-phone",
  paired_at: 1,
  connected: false,
  listening: true,
  wifi_listening: false,
  tailnet_missing: false,
  network: null,
  networks: [],
  key_problem: null,
  key_waiting_for_unlock: false,
  last_error: null,
  persist_error: null,
  reset_reason: null,
  sheet_open: false,
  pairing: null,
};

const code = (host: string): AddressQr => ({
  svg: `<svg xmlns="http://www.w3.org/2000/svg" data-host="${host}"></svg>`,
  addresses: [`<${host}>:47824`],
});

const q = <T extends Element = HTMLElement>(id: string) =>
  document.querySelector<T>(`[data-testid="${id}"]`);
const asked = () =>
  calls.filter((c) => c.cmd === "companion_address_code").length;

function Host() {
  return <PhoneSheet state={useCompanionLinkState()} onClose={vi.fn()} />;
}

async function mount(state: LinkStateView, answer: () => unknown) {
  await mountLive(<Host />, (cmd) =>
    cmd === "companion_address_code"
      ? answer()
      : cmd === "companion_link_state"
        ? state
        : cmd === "companion_pairing_open"
          ? { ...code("pairing"), expires_in_secs: 120 }
          : undefined,
  );
}
const push = async (state: LinkStateView) => {
  await act(async () => emit(LINK_STATE_EVENT, state));
  await settle();
};
async function click(id: string) {
  await act(async () => q(id)!.click());
  await settle();
}

describe("the paired sheet's address code", () => {
  it("shows only on the button, never opens pairing, and hides again", async () => {
    await mount(paired, () => code("home"));
    expect(q("phone-sheet")!.dataset.mode).toBe("paired");
    expect(asked()).toBe(0);
    expect(q("phone-sheet-address-qr")).toBeNull();

    await click("phone-sheet-address-toggle");
    expect(
      q("phone-sheet-address-qr")!.querySelector("svg[data-host=home]"),
    ).not.toBeNull();
    expect(q("phone-sheet-address")!.textContent).toBe("<home>:47824");
    expect(q("phone-sheet-countdown")).toBeNull();
    expect(q("phone-sheet-paired")!.textContent).toContain("placeholder-phone");
    expect(calls.map((c) => c.cmd)).not.toContain("companion_pairing_open");

    await click("phone-sheet-address-toggle");
    expect(q("phone-sheet-address-qr")).toBeNull();
  });

  it("follows an address change while it shows, and asks nothing while hidden", async () => {
    let host = "home";
    await mount(paired, () => code(host));
    await push({ ...paired });
    expect(asked()).toBe(0);
    await click("phone-sheet-address-toggle");
    host = "office";
    await push({ ...paired, wifi_listening: true });
    expect(q("phone-sheet-address")!.textContent).toBe("<office>:47824");
    expect(
      q("phone-sheet-address-qr")!.querySelector("svg[data-host=office]"),
    ).not.toBeNull();
  });

  it("a slow answer for the old address never replaces the new one", async () => {
    const replies: ((v: AddressQr) => void)[] = [];
    await mount(
      paired,
      () => new Promise<AddressQr>((resolve) => replies.push(resolve)),
    );
    await click("phone-sheet-address-toggle");
    await push({ ...paired, wifi_listening: true });
    expect(replies).toHaveLength(2);
    await act(async () => replies[1](code("office")));
    await act(async () => replies[0](code("home")));
    await settle();
    expect(q("phone-sheet-address")!.textContent).toBe("<office>:47824");
  });

  it("nothing listening: no button and no code; both return with a listener", async () => {
    await mount(paired, () => code("home"));
    await click("phone-sheet-address-toggle");
    await push({ ...paired, listening: false });
    expect(q("phone-sheet-address-toggle")).toBeNull();
    expect(q("phone-sheet-address-qr")).toBeNull();
    expect(q("phone-sheet-unpair")).not.toBeNull();
    await push({ ...paired });
    expect(q("phone-sheet-address-qr")).not.toBeNull();
  });

  it("a refusal replaces the code with its reason", async () => {
    let refuse = false;
    await mount(paired, () =>
      refuse
        ? Promise.reject("The phone link is not listening.")
        : code("home"),
    );
    await click("phone-sheet-address-toggle");
    refuse = true;
    await push({ ...paired });
    expect(q("phone-sheet-address-qr")).toBeNull();
    expect(q("phone-sheet-address-error")!.textContent).toBe(
      "The phone link is not listening.",
    );
  });

  it("is absent from the unpaired sheet", async () => {
    await mount({ ...paired, paired_label: null }, () => code("home"));
    expect(q("phone-sheet")!.dataset.mode).toBe("unpaired");
    expect(q("phone-sheet-address-toggle")).toBeNull();
  });
});
