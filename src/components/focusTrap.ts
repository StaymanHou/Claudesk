// Keep Tab inside a dialog (the new-project sheet and `ConfirmModal`).
//
// ⚠️ It moves focus itself on EVERY Tab, not only at the ends: WKWebView's native Tab skips buttons
// unless macOS keyboard navigation is on, so "the last tabbable control" is not the browser's.
//
// ⚠️ Call it from a key handler ON the dialog, never from a document listener: a `ConfirmModal` can
// cover one panel while the CC terminal beside it is in use, and Tab there is the terminal's.
// For that to hold, focus must not leave by mouse: give the dialog `tabIndex={-1}` (a click on its
// text or on a button, which WKWebView does not focus, then lands on it) and `preventDefault` a
// mousedown on the backdrop.

const FOCUSABLE = "button, input, select, textarea, a[href], [tabindex]";

function tabStops(container: HTMLElement): HTMLElement[] {
  return [...container.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (el) => el.tabIndex >= 0 && !el.matches(":disabled"),
  );
}

/** The parts of a (React or DOM) keyboard event this reads. */
export interface TabKeyEvent {
  key: string;
  shiftKey: boolean;
  metaKey: boolean;
  ctrlKey: boolean;
  altKey: boolean;
  preventDefault(): void;
}

/** On Tab / ⇧Tab, move focus to the next / previous control in `container`, wrapping. */
export function trapTab(e: TabKeyEvent, container: HTMLElement): void {
  if (e.key !== "Tab" || e.metaKey || e.ctrlKey || e.altKey) return;
  e.preventDefault();
  const stops = tabStops(container);
  if (stops.length === 0) return;
  const at = stops.indexOf(document.activeElement as HTMLElement);
  const last = stops.length - 1;
  const next = e.shiftKey
    ? at <= 0
      ? last
      : at - 1
    : at === last
      ? 0
      : at + 1;
  const target = stops[next];
  target.focus();
  // What the native Tab does in a text field.
  if (target instanceof HTMLInputElement) target.select();
}
