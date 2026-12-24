// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { act, StrictMode } from "react";
import { emit } from "@tauri-apps/api/event";
import { PROBLEMS_EVENT, StatusChannelNotice } from "../StatusChannelNotice";
import {
  mountLive,
  settle,
  teardownLive,
} from "../components/picker/__tests__/livePicker";

afterEach(teardownLive);

const notices = () => [
  ...document.querySelectorAll<HTMLElement>(
    '[data-testid="status-channel-notice"]',
  ),
];
const push = async (list: string[]) => {
  await act(async () => emit(PROBLEMS_EVENT, list));
  await settle();
};
const dismiss = async (i: number) => {
  await act(async () => notices()[i].querySelector("button")!.click());
};
const mount = (answer: unknown) =>
  mountLive(
    <StrictMode>
      <StatusChannelNotice />
    </StrictMode>,
    (cmd) => (cmd === "status_channel_problems" ? answer : undefined),
  );

const A = "couldn't register the Claudesk hook in /a/settings.json: bad JSON";
const B = "could not bind hook socket at /b/hook.sock";

describe("the status-channel notice", () => {
  it("shows a failure from before the mount, which no event carried", async () => {
    await mount([A]);
    expect(notices()).toHaveLength(1);
    expect(notices()[0].textContent).toContain(A);
    expect(notices()[0].getAttribute("role")).toBe("alert");
  });

  it("shows nothing when nothing failed, or when the read answers nonsense", async () => {
    await mount([]);
    expect(notices()).toHaveLength(0);
    await teardownLive();
    await mount(undefined);
    expect(notices()).toHaveLength(0);
  });

  it("adds a later failure and never brings a dismissed one back", async () => {
    await mount([A]);
    await push([A, B]);
    expect(notices()).toHaveLength(2);
    await dismiss(0);
    expect(notices().map((n) => n.textContent?.includes(B))).toEqual([true]);
    await push([A, B, "third"]);
    expect(notices()).toHaveLength(2);
    expect(notices().some((n) => n.textContent?.includes(A))).toBe(false);
  });

  it("an older answer landing after a newer event does not shrink the list", async () => {
    let answer: (v: string[]) => void = () => {};
    await mount(new Promise<string[]>((r) => (answer = r)));
    await push([A, B]);
    await act(async () => answer([A]));
    await settle();
    expect(notices()).toHaveLength(2);
  });
});
