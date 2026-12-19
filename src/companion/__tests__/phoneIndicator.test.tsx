// @vitest-environment jsdom
import { describe, expect, it, vi } from "vitest";
import { act } from "react";
import { createRoot } from "react-dom/client";
import { renderToStaticMarkup } from "react-dom/server";
import { Filmstrip } from "../../components/workspace/Filmstrip";
import { phoneIndicatorState } from "../PhoneIndicator";

// M21 WP3 — the phone indicator, RENDERED by the real Filmstrip (the caller, not just the
// component): absent with the link off, dim while waiting, lit while connected (arch §G).

const noop = () => {};

const render = (phoneLink: { enabled: boolean; connected: boolean } | null) => {
  const d = document.implementation.createHTMLDocument("");
  d.body.innerHTML = renderToStaticMarkup(
    <Filmstrip
      tiles={[
        { id: "ws-1", project_path: "/p/a", display_name: "a", active: true },
      ]}
      statusFor={() => "idle"}
      collapsed={false}
      onToggleCollapsed={noop}
      onPromote={noop}
      onReorder={noop}
      onAddWorkspace={noop}
      onOpenDashboard={noop}
      phoneLink={phoneLink}
      onOpenPhoneSheet={noop}
      onClose={noop}
      onPauseClose={noop}
    />,
  );
  return d;
};

const indicator = (d: Document) =>
  d.querySelector<HTMLElement>('[data-testid="phone-indicator"]');

describe("the filmstrip phone indicator", () => {
  it("is absent before the state is known and while the link is off", () => {
    expect(indicator(render(null))).toBeNull();
    expect(indicator(render({ enabled: false, connected: false }))).toBeNull();
  });

  it("is present and dim while the link is on with no phone", () => {
    const el = indicator(render({ enabled: true, connected: false }))!;
    expect(el).not.toBeNull();
    expect(el.dataset.connected).toBe("false");
    expect(el.className).not.toContain("--connected");
  });

  it("is lit while a phone is connected", () => {
    const el = indicator(render({ enabled: true, connected: true }))!;
    expect(el.dataset.connected).toBe("true");
    expect(el.className).toContain("filmstrip-phone--connected");
  });

  it("sits right after the analytics button (the trailing end)", () => {
    const d = render({ enabled: true, connected: false });
    const dash = d.querySelector('[data-testid="filmstrip-open-dashboard"]')!;
    expect(dash.nextElementSibling).toBe(indicator(d));
  });

  it("phoneIndicatorState: off → absent, on → waiting, connected → connected", () => {
    expect(phoneIndicatorState(undefined)).toBe("absent");
    expect(phoneIndicatorState({ enabled: false, connected: true })).toBe(
      "absent",
    );
    expect(phoneIndicatorState({ enabled: true, connected: false })).toBe(
      "waiting",
    );
    expect(phoneIndicatorState({ enabled: true, connected: true })).toBe(
      "connected",
    );
  });

  it("a click in the real Filmstrip calls onOpenPhoneSheet", async () => {
    (
      globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
    ).IS_REACT_ACT_ENVIRONMENT = true;
    const onOpen = vi.fn();
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root = createRoot(host);
    await act(async () =>
      root.render(
        <Filmstrip
          tiles={[
            {
              id: "ws-1",
              project_path: "/p/a",
              display_name: "a",
              active: true,
            },
          ]}
          statusFor={() => "idle"}
          collapsed={false}
          onToggleCollapsed={noop}
          onPromote={noop}
          onReorder={noop}
          onAddWorkspace={noop}
          onOpenDashboard={noop}
          phoneLink={{ enabled: true, connected: false }}
          onOpenPhoneSheet={onOpen}
          onClose={noop}
          onPauseClose={noop}
        />,
      ),
    );
    await act(async () =>
      host
        .querySelector<HTMLElement>('[data-testid="phone-indicator"]')!
        .click(),
    );
    expect(onOpen).toHaveBeenCalledTimes(1);
    await act(async () => root.unmount());
    host.remove();
  });
});
