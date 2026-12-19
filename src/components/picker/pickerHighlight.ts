// M21 WP4 Phase 3 — the picker's ONE selection model (operator decision Q1, 2026-12-19): a
// highlighted row moved by ↑/↓ in the filter box on the Mac keyboard AND by the phone's `picker`
// action, opened by ⏎ (or the phone's `enter`) through the row's own click path. Pure.
//
// The index is over the VISIBLE (filtered) project rows in display order (the not-open rows, then
// the "Open" group), so it always names something the operator can see. It starts on the first
// row, is clamped when the list narrows, and goes back to the first row when the filter changes.

/** The highlighted index after moving `delta` rows; clamped to the list (no wrap). */
export function moveHighlight(
  index: number,
  delta: number,
  count: number,
): number {
  if (count <= 0) return 0;
  return Math.max(0, Math.min(count - 1, clampHighlight(index, count) + delta));
}

/** The index actually shown for `count` rows (a narrowed list pulls it back in range). */
export function clampHighlight(index: number, count: number): number {
  if (count <= 0) return 0;
  return Math.max(0, Math.min(count - 1, index));
}
