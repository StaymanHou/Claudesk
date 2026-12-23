// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { EditorView } from "@codemirror/view";
import { EditorState } from "@codemirror/state";
import { NOTHING_TO_SCROLL, scrollBy, scrollSlot } from "../panelScroll";
import "../../test-support/cm6JsdomShims";

// M21 WP4 Phase 2 — the right-panel scroll for the Editor / Diff (CM6) and Docs (plain) tabs, and
// the honesty rule every scroll shares: `true` only when the view actually MOVED.

/** Give `el` a layout box jsdom does not compute, with a browser-like clamp on `scrollTop`. */
function box(el: HTMLElement, client: number, content: number) {
  let top = 0;
  Object.defineProperty(el, "clientHeight", {
    configurable: true,
    value: client,
  });
  Object.defineProperty(el, "scrollHeight", {
    configurable: true,
    value: content,
  });
  Object.defineProperty(el, "scrollTop", {
    configurable: true,
    get: () => top,
    set: (v: number) => {
      top = Math.max(0, Math.min(content - client, v));
    },
  });
}

const views: EditorView[] = [];
afterEach(() => {
  views.splice(0).forEach((v) => v.destroy());
  document.body.innerHTML = "";
});

describe("scrollBy", () => {
  it("moves and says so; at an end, or when content fits, or with no layout, says it did not", () => {
    const el = document.createElement("div");
    box(el, 100, 300);
    expect(scrollBy(el, 50)).toBe(true);
    expect(el.scrollTop).toBe(50);
    expect(scrollBy(el, -500)).toBe(true); // clamps to 0: it moved
    expect(scrollBy(el, -10)).toBe(false); // already at the top
    const fits = document.createElement("div");
    box(fits, 100, 100);
    expect(scrollBy(fits, 20)).toBe(false);
    const hidden = document.createElement("div");
    box(hidden, 0, 300); // display:none
    expect(scrollBy(hidden, 20)).toBe(false);
  });
});

describe("scrollSlot", () => {
  it("a CM6 front tab (Editor / Diff) scrolls its own scrollDOM by whole lines", () => {
    const slot = document.createElement("div");
    document.body.appendChild(slot);
    const view = new EditorView({
      state: EditorState.create({ doc: "x\n".repeat(200) }),
      parent: slot,
    });
    views.push(view);
    box(view.scrollDOM, 100, 4000);
    expect(scrollSlot(slot, 3)).toBe(true);
    expect(view.scrollDOM.scrollTop).toBe(3 * view.defaultLineHeight);
  });

  it("a plain front tab scrolls its first overflowing element", () => {
    const slot = document.createElement("div");
    const inner = document.createElement("div");
    slot.appendChild(inner);
    box(slot, 100, 100); // the slot itself does not overflow
    box(inner, 100, 900);
    expect(scrollSlot(slot, 2)).toBe(true);
    expect(inner.scrollTop).toBeGreaterThan(0);
  });

  it("Docs with no document shown moves nothing: the list is not a fallback", () => {
    const slot = document.createElement("div");
    slot.innerHTML =
      '<div class="docs-panel"><ul class="docs-list"></ul></div>';
    const list = slot.querySelector<HTMLElement>(".docs-list")!;
    box(list, 100, 900);
    expect(scrollSlot(slot, 2)).toBe(false);
    expect(list.scrollTop).toBe(0);
  });

  it("nothing to scroll, or no slot, is false (the caller answers surface_absent)", () => {
    const slot = document.createElement("div");
    box(slot, 100, 100);
    expect(scrollSlot(slot, 2)).toBe(false);
    expect(scrollSlot(null, 2)).toBe(false);
  });

  it("the refusal text is EXACTLY what the phone matches (a reword must be told to the companion)", () => {
    expect(NOTHING_TO_SCROLL).toBe("Nothing to scroll in that direction.");
  });
});
