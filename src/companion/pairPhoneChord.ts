// M21 WP3 — the Pair Phone chord (⌘⇧M, "mobile"; arch/companion-link.md §G).
//
// Pure predicate, same posture as newWorkspaceChord.ts / dashboardChord.ts. REGISTERED in
// App.tsx's app-level capture-phase listener, NOT gated on `view`: the Phone sheet is
// app-global, reachable from the picker and from an open workspace alike.
//
// ⌘⇧M is free of app, CM6 and system hotkeys (checked 2026-12-18, WP1 1.5). It shares its chord
// only with Terminal's text Service "Open man Page in Terminal" (operator decision A: kept, the
// same class as ⌘⇧A / ⌘⇧F / ⌘⇧L). WP6.5(c) tries the real keystroke with text selected.

import type { ChordEvent } from "../components/workspace/chordEvent";

/** A minimal keydown shape — the canonical {@link ChordEvent}. */
export type PairPhoneChordEvent = ChordEvent;

/**
 * True iff `e` is ⌘ + Shift + "m" (case-insensitive: with Shift held macOS reports "M").
 * Ctrl/Alt permissive, like the sibling ⌘⇧ chords.
 */
export function isPairPhoneChord(e: PairPhoneChordEvent): boolean {
  return e.metaKey && e.shiftKey && e.key.toLowerCase() === "m";
}
