// @vitest-environment jsdom
// paydown-2026-11-27 WP5 — `useTauriListen` under <StrictMode> delivers each event ONCE.
//
// StrictMode mounts, cleans up and re-mounts every effect. The first run's `listen` is still
// pending at its cleanup, so it unlistens late, from the `cancelled` branch. Tauri's unlisten can
// then fail (`listeners[eventId].handlerId`) and leave that first listener attached; both
// listeners share the instance's `handlerRef`, so every event reached the handler twice (seen
// live at M18 WP6 as doubled install-log lines). The fake below reproduces that: a listen that
// resolves later, and an unlisten that fails for a listener unlistened late, without detaching it.
// ⚠️ Tauri's real unlisten is ASYNC (`async () => _unlisten(…)`), so the live failure is a REJECTED
// PROMISE; the sync throw is covered too because `safeUnlisten` promises to swallow both.
import { afterEach, describe, expect, it, vi } from "vitest";
import { act, StrictMode } from "react";
import { createRoot, type Root } from "react-dom/client";

(
  globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }
).IS_REACT_ACT_ENVIRONMENT = true;

type Cb = (e: { payload: unknown }) => void;
const attached = new Set<Cb>();
const failure = vi.hoisted(() => ({
  shape: "rejects" as "rejects" | "throws",
}));
const lateUnlisten = () => {
  throw new TypeError(
    "undefined is not an object (evaluating 'listeners[eventId].handlerId')",
  );
};

vi.mock("@tauri-apps/api/event", () => ({
  listen: (_event: string, cb: Cb) => {
    attached.add(cb);
    return new Promise<() => void>((resolve) =>
      setTimeout(
        () =>
          // Tauri's late-unlisten failure: the listener stays attached.
          resolve(
            failure.shape === "rejects"
              ? async () => lateUnlisten()
              : lateUnlisten,
          ),
        0,
      ),
    );
  },
}));

import { useTauriListen } from "../useTauriListen";

let root: Root | null = null;
let host: HTMLDivElement | null = null;

afterEach(() => {
  act(() => root?.unmount());
  host?.remove();
  root = null;
  host = null;
  attached.clear();
});

function emit(payload: unknown) {
  for (const cb of [...attached]) cb({ payload });
}

describe("useTauriListen under StrictMode", () => {
  it.each(["rejects", "throws"] as const)(
    "delivers each event once, and a late unlisten that %s is not unhandled",
    async (shape) => {
      failure.shape = shape;
      const calls: unknown[] = [];
      const rejections: unknown[] = [];
      // jsdom fires no `unhandledrejection`; Node reports it on the process.
      const onRejection = (reason: unknown) => rejections.push(reason);
      process.on("unhandledRejection", onRejection);
      function Probe() {
        useTauriListen<number>("probe-event", (e) => calls.push(e.payload));
        return null;
      }
      host = document.createElement("div");
      document.body.appendChild(host);
      root = createRoot(host);
      await act(async () => {
        root!.render(
          <StrictMode>
            <Probe />
          </StrictMode>,
        );
      });
      // Let both `listen` promises resolve (the first one unlistens late and fails).
      await act(async () => {
        await new Promise((r) => setTimeout(r, 10));
      });
      // StrictMode's double mount registered two listeners with the fake; one must stay silent.
      expect(attached.size).toBe(2);
      emit(1);
      emit(2);
      expect(calls).toEqual([1, 2]);
      process.off("unhandledRejection", onRejection);
      expect(rejections).toEqual([]);
    },
  );
});
