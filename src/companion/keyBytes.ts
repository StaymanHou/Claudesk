// M21 WP4 — the phone's `keys` for a workspace whose focus record is the TERMINAL (arch §F).
//
// The keys become the exact bytes the real key press sends a VT terminal, written into the CC
// session through the injection funnel (`injectCommand` → `cc_inject`), never a synthetic
// `KeyboardEvent` (it skips native defaults) and never `cc_input` (the operator's own typing).
// A remote pane is prepared by `cc_inject` itself (leaves tmux copy-mode first).
//
// Rust has already validated the list (≤ 64 entries, named keys from the fixed set, text ≤ 8
// characters); an unknown named key here is a Claudesk bug and is refused, not guessed.

import { encodeBase64 } from "../cc/bridge";
import { injectCommand } from "../components/workspace/autoResumeFire";
import type { KeyEntry } from "./linkBridge";
import { isNamedKey, type NamedKey } from "./namedKeys";

/** The byte each named key sends (normal cursor-key mode). */
export const VT_KEYS: Readonly<Record<NamedKey, string>> = {
  up: "\x1b[A",
  down: "\x1b[B",
  right: "\x1b[C",
  left: "\x1b[D",
  enter: "\r",
  esc: "\x1b",
  tab: "\t",
  backspace: "\x7f",
};

/** The keys as one terminal input string, in order; `null` for an unknown named key. Pure. */
export function vtBytes(keys: readonly KeyEntry[]): string | null {
  let out = "";
  for (const k of keys) {
    if ("text" in k) {
      out += k.text;
      continue;
    }
    if (!isNamedKey(k.key)) return null;
    out += VT_KEYS[k.key];
  }
  return out;
}

/** `injectCommand`'s payload builder for these keys (UTF-8 → base64). Pure. */
export function vtPayload(bytes: string): () => string {
  return () => encodeBase64(bytes);
}

/**
 * Write `keys` into the CC session `sessionId` through THE injection funnel. Purpose `core`:
 * arrows, ⏎ and short text are stock input every agent CLI accepts (they answer an agy prompt as
 * much as a CC one), never a workflow command. Resolves the plain-words reason when nothing was
 * written, else `null`.
 */
export async function sendTerminalKeys(
  sessionId: string,
  keys: readonly KeyEntry[],
): Promise<string | null> {
  const bytes = vtBytes(keys);
  if (bytes === null) return "Claudesk did not recognise a key.";
  return sendTerminalBytes(sessionId, bytes, `${keys.length} companion key(s)`);
}

/**
 * Write raw terminal input (keys, or the wheel ticks of a `scroll` on a mouse-tracking TUI) into
 * the CC session through THE injection funnel, purpose `core` (stock input any agent accepts).
 * Resolves the plain-words reason when nothing was written, else `null`.
 */
export async function sendTerminalBytes(
  sessionId: string,
  bytes: string,
  what: string,
): Promise<string | null> {
  const refusal = await injectCommand(
    sessionId,
    what,
    "companion keys",
    vtPayload(bytes),
    "core",
  );
  return refusal === null ? null : `Nothing was sent: ${refusal.reason}`;
}
