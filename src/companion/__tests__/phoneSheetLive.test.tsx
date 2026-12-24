// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, useState } from "react";
import { PhoneSheet } from "../PhoneSheet";
import type { LinkStateView, PairingQr } from "../linkState";
import {
  calls,
  mountLive,
  settle,
  teardownLive,
} from "../../components/picker/__tests__/livePicker";

// M21 WP3 — the Phone sheet, mounted live (real component, real clicks, mocked IPC). One test
// per state in arch/companion-link.md §G, plus the actions each state offers. ⚠️ No real
// address, fingerprint or label: placeholders only (public repo).

afterEach(teardownLive);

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
  network: null,
  networks: [],
};

const QR: PairingQr = {
  svg: '<svg xmlns="http://www.w3.org/2000/svg" data-qr="yes"><rect/></svg>',
  expires_in_secs: 120,
  addresses: ["<tailnet-host>:47824"],
};

const q = <T extends Element = HTMLElement>(id: string) =>
  document.querySelector<T>(`[data-testid="${id}"]`);
const cmds = () => calls.map((c) => c.cmd);

async function mount(state: LinkStateView, ipc?: (cmd: string) => unknown) {
  const onClose = vi.fn();
  await mountLive(<PhoneSheet state={state} onClose={onClose} />, (cmd) => {
    const r = ipc?.(cmd);
    if (r !== undefined) return r;
    if (cmd === "companion_pairing_open") return QR;
    return base;
  });
  return { onClose };
}

async function click(id: string) {
  await act(async () => q(id)!.click());
  await settle();
}

describe("the Phone sheet", () => {
  it("is portaled into the fixed dialog layer and takes focus", async () => {
    await mount({ ...base, paired_label: "placeholder-phone", paired_at: 1 });
    const sheet = q("phone-sheet")!;
    expect(sheet.closest(".picker-dialog-layer")).not.toBeNull();
    expect(document.activeElement).toBe(sheet);
  });

  it("unpaired: shows a fresh QR by itself, with the countdown and the address", async () => {
    await mount(base);
    expect(cmds()).toContain("companion_pairing_open");
    expect(q("phone-sheet")!.dataset.mode).toBe("unpaired");
    expect(q("phone-sheet-qr")!.querySelector("svg[data-qr]")).not.toBeNull();
    expect(q("phone-sheet-countdown")!.textContent).toMatch(/^[12]:\d\d$/);
    expect(q("phone-sheet-address")!.textContent).toBe("<tailnet-host>:47824");
    expect(q("phone-sheet-new-code")).toBeNull();
  });

  it("unpaired with the link OFF: opening still shows a code (it turns the link on, arch §B)", async () => {
    await mount({ ...base, enabled: false, listening: false });
    expect(cmds()).toContain("companion_pairing_open");
  });

  it("a used code: no QR, says so, offers New code, which asks for another", async () => {
    await mount({
      ...base,
      pairing: {
        consumed: true,
        expired: false,
        pending_label: null,
        expires_in_secs: 100,
      },
    });
    expect(q("phone-sheet-qr")).toBeNull();
    expect(q("phone-sheet-no-code")!.textContent).toContain("has been used");
    const before = cmds().filter((c) => c === "companion_pairing_open").length;
    await click("phone-sheet-new-code");
    expect(cmds().filter((c) => c === "companion_pairing_open").length).toBe(
      before + 1,
    );
  });

  it("a pairing open that fails says why in plain words", async () => {
    // What the backend reports with no tailnet address: on, not listening.
    await mount({ ...base, listening: false }, (cmd) =>
      cmd === "companion_pairing_open"
        ? Promise.reject("No tailnet address: is Tailscale running?")
        : undefined,
    );
    expect(q("phone-sheet-qr")).toBeNull();
    const errs = [
      ...document.querySelectorAll('[data-testid="phone-sheet-error"]'),
    ];
    expect(errs.map((e) => e.textContent)).toContain(
      "No tailnet address: is Tailscale running?",
    );
  });

  it("pairing request: 'Pair this phone?' with the label, Cancel focused; Pair confirms", async () => {
    await mount({
      ...base,
      pairing: {
        consumed: true,
        expired: false,
        pending_label: "placeholder-phone",
        expires_in_secs: 90,
      },
    });
    const dialog = q("confirm-dialog")!;
    expect(dialog.textContent).toContain("Pair this phone?");
    expect(dialog.textContent).toContain("placeholder-phone");
    expect(document.activeElement).toBe(q("confirm-pair-cancel"));
    await click("confirm-pair-confirm");
    expect(cmds()).toContain("companion_pairing_confirm");
    expect(cmds()).not.toContain("companion_pairing_cancel");
  });

  it("pairing request: Cancel declines", async () => {
    await mount({
      ...base,
      pairing: {
        consumed: true,
        expired: false,
        pending_label: "placeholder-phone",
        expires_in_secs: 90,
      },
    });
    await click("confirm-pair-cancel");
    expect(cmds()).toContain("companion_pairing_cancel");
    expect(cmds()).not.toContain("companion_pairing_confirm");
  });

  it("paired: label, date and Unpair; no QR and no new pairing window", async () => {
    await mount({
      ...base,
      paired_label: "placeholder-phone",
      paired_at: 1_766_000_000,
      connected: true,
    });
    expect(q("phone-sheet")!.dataset.mode).toBe("paired");
    expect(q("phone-sheet-paired")!.textContent).toContain("placeholder-phone");
    expect(q("phone-sheet-paired")!.textContent).toContain("Connected");
    expect(q("phone-sheet-paired")!.textContent).toMatch(/Paired .*\d{4}/);
    expect(q("phone-sheet-qr")).toBeNull();
    expect(cmds()).not.toContain("companion_pairing_open");
  });

  it("Unpair confirms first, naming the loss, Cancel focused; confirming unpairs", async () => {
    await mount({ ...base, paired_label: "placeholder-phone", paired_at: 1 });
    await click("phone-sheet-unpair");
    expect(cmds()).not.toContain("companion_unpair");
    const dialog = q("confirm-dialog")!;
    expect(dialog.textContent).toContain("must scan a new pairing code");
    expect(document.activeElement).toBe(q("confirm-unpair-cancel"));
    await click("confirm-unpair-go");
    expect(cmds()).toContain("companion_unpair");
  });

  it("link off (paired): says nothing listens; the switch is off; turning it on enables", async () => {
    await mount({
      ...base,
      enabled: false,
      listening: false,
      paired_label: "placeholder-phone",
      paired_at: 1,
    });
    expect(q("phone-sheet")!.dataset.mode).toBe("off");
    expect(q("phone-sheet-off")!.textContent).toContain("Nothing listens");
    const sw = q<HTMLInputElement>("phone-sheet-switch")!;
    expect(sw.checked).toBe(false);
    await click("phone-sheet-switch");
    const call = calls.find((c) => c.cmd === "companion_set_enabled");
    expect(call?.args).toEqual({ enabled: true });
  });

  it("key unreadable: the reason, Try again, Reset (confirms); no QR, no pairing window", async () => {
    await mount({
      ...base,
      listening: false,
      key_problem:
        "Claudesk could not read the link key (the keychain refused this build).",
    });
    expect(q("phone-sheet")!.dataset.mode).toBe("key-unreadable");
    expect(q("phone-sheet-key-problem")!.textContent).toContain(
      "could not read the link key",
    );
    expect(q("phone-sheet-qr")).toBeNull();
    expect(cmds()).not.toContain("companion_pairing_open");
    await click("phone-sheet-key-retry");
    expect(cmds()).toContain("companion_key_retry");
    await click("phone-sheet-reset-key");
    expect(q("confirm-dialog")!.textContent).toContain("pair again");
    expect(cmds()).not.toContain("companion_key_reset");
    await click("confirm-reset-go");
    expect(cmds()).toContain("companion_key_reset");
  });

  it("waiting for the keychain: says so and offers ONLY Reset", async () => {
    await mount({
      ...base,
      listening: false,
      key_problem:
        "Claudesk could not read the link key (the keychain is locked).",
      key_waiting_for_unlock: true,
    });
    expect(q("phone-sheet")!.dataset.mode).toBe("key-waiting");
    expect(q("phone-sheet-key-waiting")!.textContent).toContain(
      "Waiting for the keychain to unlock",
    );
    expect(q("phone-sheet-key-retry")).toBeNull();
    expect(q("phone-sheet-reset-key")).not.toBeNull();
  });

  it("shows a failed save and a listener error in plain words", async () => {
    await mount({
      ...base,
      paired_label: "placeholder-phone",
      paired_at: 1,
      persist_error:
        "Could not save the phone link settings: permission denied",
      last_error:
        "Port 47824 is already in use, so the phone link cannot listen.",
    });
    const errs = [
      ...document.querySelectorAll('[data-testid="phone-sheet-error"]'),
    ].map((e) => e.textContent);
    expect(errs).toEqual([
      "Could not save the phone link settings: permission denied",
      "Port 47824 is already in use, so the phone link cannot listen.",
    ]);
  });

  it("Done tells the backend the sheet closed, then hides it", async () => {
    const { onClose } = await mount({
      ...base,
      paired_label: "placeholder-phone",
      paired_at: 1,
    });
    await click("phone-sheet-close");
    expect(cmds()).toContain("companion_pairing_close");
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("Esc closes the sheet, but an Esc a confirm dialog handled does not", async () => {
    const { onClose } = await mount({
      ...base,
      paired_label: "placeholder-phone",
      paired_at: 1,
    });
    await click("phone-sheet-unpair");
    await act(async () => {
      q("confirm-dialog")!.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      );
    });
    await settle();
    expect(q("confirm-dialog")).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
    await act(async () => {
      q("phone-sheet")!.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      );
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("a failed command is shown in plain words (no unhandled rejection)", async () => {
    await mount(
      { ...base, paired_label: "placeholder-phone", paired_at: 1 },
      (cmd) =>
        cmd === "companion_unpair"
          ? Promise.reject("Could not save the phone link settings: denied")
          : undefined,
    );
    await click("phone-sheet-unpair");
    await click("confirm-unpair-go");
    const errs = [
      ...document.querySelectorAll('[data-testid="phone-sheet-error"]'),
    ].map((e) => e.textContent);
    expect(errs).toContain("Could not save the phone link settings: denied");
  });

  it("closing gives the focus back to what had it before", async () => {
    const before = document.createElement("textarea");
    document.body.appendChild(before);
    before.focus();
    await mount({ ...base, paired_label: "placeholder-phone", paired_at: 1 });
    expect(document.activeElement).toBe(q("phone-sheet"));
    await click("phone-sheet-close");
    expect(document.activeElement).toBe(before);
    before.remove();
  });

  it("Esc reaches the sheet first (window capture): a document listener behind it never sees it", async () => {
    // App's overlay Esc handler is a DOCUMENT capture listener; this stands in for it.
    const behind = vi.fn();
    document.addEventListener("keydown", behind, true);
    const { onClose } = await mount({
      ...base,
      paired_label: "placeholder-phone",
      paired_at: 1,
    });
    await act(async () => {
      document.body.dispatchEvent(
        new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
      );
    });
    document.removeEventListener("keydown", behind, true);
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(behind).not.toHaveBeenCalled();
  });

  // ---- state changes while the sheet is open (a wrapper re-renders it with new state) ----

  let setLive: ((s: LinkStateView) => void) | null = null;
  function Live({ initial }: { initial: LinkStateView }) {
    const [s, set] = useState(initial);
    setLive = set;
    return <PhoneSheet state={s} onClose={() => {}} />;
  }
  async function push(next: LinkStateView) {
    await act(async () => setLive!(next));
    await settle();
  }
  const errorTexts = () =>
    [...document.querySelectorAll('[data-testid="phone-sheet-error"]')].map(
      (e) => e.textContent,
    );

  it("a pairing-open error goes away once the link is listening again", async () => {
    const down = { ...base, listening: false };
    await mountLive(<Live initial={down} />, (cmd) =>
      cmd === "companion_pairing_open"
        ? Promise.reject("No tailnet address: is Tailscale running?")
        : base,
    );
    expect(errorTexts()).toContain("No tailnet address: is Tailscale running?");
    await push({ ...base, listening: true });
    expect(errorTexts()).toEqual([]);
  });

  // The link was off and there is no tailnet: the first open is refused, then the trusted Wi-Fi
  // is read and its listener comes up.
  const opens = () =>
    cmds().filter((c) => c === "companion_pairing_open").length;
  const wifiOnly = { ...base, listening: false, tailnet_missing: true };

  it("an automatic open refused for lack of a listener is asked once more when one appears", async () => {
    let refuse = true;
    await mountLive(<Live initial={wifiOnly} />, (cmd) => {
      if (cmd !== "companion_pairing_open") return base;
      return refuse ? Promise.reject("not listening") : QR;
    });
    expect(opens()).toBe(1);
    await push({ ...wifiOnly }); // still nothing listening: nothing to retry
    expect(opens()).toBe(1);
    refuse = false;
    await push({ ...wifiOnly, listening: true });
    expect(opens()).toBe(2);
    expect(q("phone-sheet-qr")).not.toBeNull();
    // Later listener changes ask for nothing.
    await push(wifiOnly);
    await push({ ...wifiOnly, listening: true });
    expect(opens()).toBe(2);
  });

  it("the automatic retry happens once, and never for a phone paired meanwhile", async () => {
    const reject = (cmd: string) =>
      cmd === "companion_pairing_open" ? Promise.reject("not listening") : base;
    await mountLive(<Live initial={wifiOnly} />, reject);
    await push({ ...wifiOnly, listening: true });
    await push(wifiOnly);
    await push({ ...wifiOnly, listening: true });
    expect(opens()).toBe(2);
    await teardownLive();

    await mountLive(<Live initial={wifiOnly} />, reject);
    const before = opens();
    await push({
      ...wifiOnly,
      listening: true,
      paired_label: "p",
      paired_at: 1,
    });
    expect(opens()).toBe(before);
  });

  it("a code shown by New code meanwhile is not replaced when a listener appears", async () => {
    let refuse = true;
    await mountLive(<Live initial={wifiOnly} />, (cmd) => {
      if (cmd !== "companion_pairing_open") return base;
      return refuse ? Promise.reject("not listening") : QR;
    });
    refuse = false;
    await click("phone-sheet-new-code");
    expect(opens()).toBe(2);
    await push({ ...wifiOnly, listening: true });
    expect(opens()).toBe(2);
  });

  it("opened while the keychain is locked: shows a code by itself once it unlocks", async () => {
    const locked = {
      ...base,
      listening: false,
      key_problem:
        "Claudesk could not read the link key (the keychain is locked).",
      key_waiting_for_unlock: true,
    };
    await mountLive(<Live initial={locked} />, (cmd) =>
      cmd === "companion_pairing_open" ? QR : base,
    );
    expect(cmds()).not.toContain("companion_pairing_open");
    await push(base); // unlocked, unpaired
    expect(cmds()).toContain("companion_pairing_open");
    expect(q("phone-sheet-qr")).not.toBeNull();
  });
});
