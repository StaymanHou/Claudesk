// M21 WP4 — the phone's `scroll {panel: "right"}` on a CM6 or plain right-panel tab (arch §F).
//
// The front tab's slot is found by its id (`panel-<kind>-<workspaceId>`); a CM6 surface (Editor,
// Diff) scrolls its own `scrollDOM` by whole lines of its own line height, Docs scrolls its rendered
// document (never the list above it), and anything else its first scrollable element, both by a
// nominal line. The Prompt and the right-panel
// terminal are scrolled by their owners' handles, not here.
//
// ⚠️ A slot with no layout (a background workspace is `display:none`) cannot scroll: setting
// `scrollTop` there is silently ignored. `false` lets the caller say so instead of answering ok.

import { EditorView } from "@codemirror/view";

/**
 * What a scroll that moved nothing answers (already at the top/bottom, or nothing overflows).
 * ⚠️ The phone matches this EXACT text as the end of the content and stops silently; a reword
 * needs a message to the claudesk-companion inbox first.
 */
export const NOTHING_TO_SCROLL = "Nothing to scroll in that direction.";

/** Pixels per line where no editor says otherwise. */
const NOMINAL_LINE_PX = 18;

/**
 * Scroll `el` by `px` and say whether it MOVED. ⚠️ `true` only on a real change of `scrollTop`:
 * content that fits, or a scroller already at that end, answers `false` (a silent non-action
 * must not read as done). An element with no layout (`display:none`) never moves.
 */
export function scrollBy(el: HTMLElement, px: number): boolean {
  if (el.clientHeight === 0) return false;
  const before = el.scrollTop;
  el.scrollTop = before + px;
  return el.scrollTop !== before;
}

/** Scroll the front tab inside `slot` by `lines`. `false` when nothing moved. */
export function scrollSlot(slot: Element | null, lines: number): boolean {
  if (!slot) return false;
  const cm = slot.querySelector(".cm-editor");
  const view = cm ? EditorView.findFromDOM(cm as HTMLElement) : null;
  if (view) return scrollBy(view.scrollDOM, lines * view.defaultLineHeight);
  // Docs has two scroll boxes and the list comes first. Only the document answers the phone: at its
  // end, or with no document shown, nothing moves (a flick must not run on into the list).
  if (slot.querySelector(".docs-panel")) {
    const doc = slot.querySelector<HTMLElement>(".docs-content");
    return doc !== null && scrollBy(doc, lines * NOMINAL_LINE_PX);
  }
  const all = [slot, ...slot.querySelectorAll("*")] as HTMLElement[];
  const scroller = all.find((el) => el.scrollHeight > el.clientHeight + 1);
  if (!scroller) return false;
  return scrollBy(scroller, lines * NOMINAL_LINE_PX);
}
