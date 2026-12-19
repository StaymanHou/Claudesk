// M10.9 WP2 Phase 3 — which app-level overlay an Esc keypress dismisses.
//
// Claudesk has two app-level overlays that both close on Esc: the ⌘⇧A time-analytics
// dashboard (z-index 40) and the ⌘, Settings panel (z-index 45). One keypress must
// dismiss only the FRONT one — the higher z-index wins, and the other stays open.
//
// ## Why this is a pure function and not three lines inline
// It was inline, and it shipped a bug that three green tests missed. The first version
// read a flag assigned inside a `setShowSettings` UPDATER and checked it on the next
// line; React defers updater callbacks, so the flag was still `false` at the guard and a
// single Esc closed BOTH overlays. The wiring test asserted the two branches appeared in
// the right ORDER IN THE SOURCE — which was true, and irrelevant, because source order is
// not execution order.
//
// Extracting the decision makes it a value, not a control-flow accident: it can be
// asserted directly for every combination of open overlays, with no React, no DOM, and no
// batching semantics in the way. The caller's only job is to read current state (via a
// latest-ref, since the listener registers once) and apply the verdict.
//
// A third overlay added later belongs HERE, in the union and the table below — not as
// another `if` in the keydown handler.
//
// A dialog stacked INSIDE one of these overlays (F-b's New-profile wizard, the profile Delete
// confirm) is not an app-level overlay: it owns Esc via `useEscCapture` (a window capture
// listener, which runs before App's document one) instead of an entry here.
//
// ⚠️ The M21 Phone sheet (`companion/PhoneSheet.tsx`, z-index 60) is app-level but ALSO owns Esc
// via `useEscCapture`, not an entry here: it is the front-most layer whenever it is open (it can be
// opened over all three above), and it has confirms of its own that must take Esc before it does.
// So it is never in this table's contest; one Esc on it never reaches App's handler.

/** Which overlays are currently mounted. */
export interface OverlayState {
  /** The ⌘⇧A global time-analytics dashboard (z-index 40). */
  dashboard: boolean;
  /** The ⌘, Settings panel (z-index 45 — in front of the dashboard). */
  settings: boolean;
  /**
   * The M10.9 WP3 one-time workflow-features invite (z-index 50 — front-most).
   *
   * It outranks Settings because it can OPEN Settings behind itself: its primary button
   * routes there and highlights the gate row. If Settings won the Esc contest, one keypress
   * would close the panel the user was just sent to while leaving the invite up — backwards.
   */
  invite: boolean;
}

/**
 * The overlay an Esc keypress should dismiss, or `null` when Esc is not ours to consume.
 *
 * `null` is meaningful: with no overlay open, Esc must pass through untouched so the
 * editor, finder, palette, and terminal keep their own Esc handling. Swallowing it to do
 * nothing is the "registered-with-a-no-op-handler" shape the gate's seam contract forbids
 * elsewhere in this milestone.
 */
export function escDismissTarget(
  state: OverlayState,
): "invite" | "settings" | "dashboard" | null {
  // Front-most first. The invite (50) outranks Settings (45), which outranks the dashboard
  // (40), so one keypress peels exactly one layer: the user is returned to the surface they
  // came from, never dumped out of two at once.
  //
  // Esc on the invite means `[Later]`, not `[Dismiss]` — see App.tsx's handler. Treating a
  // keypress as PERMANENT suppression of a one-time pitch would be the same mislabeled-control
  // bug the three-button model was introduced to fix.
  if (state.invite) return "invite";
  if (state.settings) return "settings";
  if (state.dashboard) return "dashboard";
  return null;
}
