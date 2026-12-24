// The phone's named keys (arch/companion-link.md §E delta 7): THE frontend list, read by the
// terminal's bytes (`keyBytes.ts`) and the Prompt's edits (`promptEdits.ts`). Rust's `NAMED_KEYS`
// (`companion_link/protocol.rs`) is the wire's authority; `rustParity.test.ts` pins this to it.

export const NAMED_KEYS = [
  "up",
  "down",
  "left",
  "right",
  "enter",
  "esc",
  "tab",
  "backspace",
] as const;

export type NamedKey = (typeof NAMED_KEYS)[number];

export function isNamedKey(key: string): key is NamedKey {
  return (NAMED_KEYS as readonly string[]).includes(key);
}
