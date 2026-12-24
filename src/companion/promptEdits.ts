// M21 WP4 — what the phone does to a workspace's Prompt editor (arch §F): append a dictated text,
// and act out `keys` whose focus record is the PROMPT.
//
// Each is ONE CM6 transaction on that workspace's own Prompt view, so the change goes through the
// panel's own write path (`@uiw/react-codemirror`'s `onChange` → `planEdit` → `runPlan` →
// `saveDraft`), exactly as typing does. Never `saveDraft` directly: the mounted view holds the
// live buffer and would overwrite a store-only write at its next flush.
//
// ⚠️ LAYOUT-FREE. A background workspace's Prompt is `display:none` (and a hidden window gets no
// rAF), so nothing here may measure: arrows move by DOCUMENT lines and characters computed from
// the state, never by `moveVertically` / screen coordinates. On a wrapped line, ↑/↓ therefore step
// a logical line, not a visual row (stated, not hidden).
//
// The Prompt has no default keymap (`basicSetup={false}`), so `tab` / `esc` have no editor command
// to mirror; WP4 defines them: `tab` inserts a tab character (the real key would move focus out of
// the editor, which means nothing remotely), `esc` closes the find panel if it is open.

import {
  EditorSelection,
  findClusterBreak,
  type Text,
} from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { closeSearchPanel } from "@codemirror/search";
import type { KeyEntry } from "./linkBridge";
import { isNamedKey, type NamedKey } from "./namedKeys";

/** Append `text` at the END of the draft and put the caret after it. */
export function appendToPrompt(view: EditorView, text: string): void {
  const end = view.state.doc.length;
  view.dispatch({
    changes: { from: end, insert: text },
    selection: { anchor: end + text.length },
    userEvent: "input.companion",
  });
}

/** The caret after moving `dir` from `pos` in `doc`, by document lines / grapheme clusters. Pure. */
export function movedCaret(
  doc: Text,
  pos: number,
  dir: "up" | "down" | "left" | "right",
): number {
  if (dir === "left" || dir === "right") {
    const line = doc.lineAt(pos);
    const col = pos - line.from;
    if (dir === "left") {
      if (col === 0) return line.from === 0 ? 0 : line.from - 1;
      return line.from + findClusterBreak(line.text, col, false);
    }
    if (col === line.length) return line.to === doc.length ? pos : line.to + 1;
    return line.from + findClusterBreak(line.text, col, true);
  }
  const line = doc.lineAt(pos);
  const col = pos - line.from;
  const n = dir === "up" ? line.number - 1 : line.number + 1;
  if (n < 1) return 0;
  if (n > doc.lines) return doc.length;
  const target = doc.line(n);
  return target.from + Math.min(col, target.length);
}

/**
 * Act out `keys` on the Prompt view, in order: text inserts at the caret (replacing a selection),
 * arrows move it, `enter` is a NEWLINE (never send), `backspace` deletes back one cluster.
 * `false` for an unknown named key (nothing applied).
 */
export function applyPromptKeys(
  view: EditorView,
  keys: readonly KeyEntry[],
): boolean {
  const known: ({ text: string } | { key: NamedKey })[] = [];
  for (const k of keys) {
    if ("text" in k) known.push(k);
    else if (isNamedKey(k.key)) known.push({ key: k.key });
    else return false;
  }
  for (const k of known) {
    const st = view.state;
    const head = st.selection.main.head;
    if ("text" in k || k.key === "enter" || k.key === "tab") {
      const insert = "text" in k ? k.text : k.key === "enter" ? "\n" : "\t";
      view.dispatch(st.replaceSelection(insert), {
        userEvent: "input.companion",
      });
      continue;
    }
    switch (k.key) {
      case "up":
      case "down":
      case "left":
      case "right":
        view.dispatch({
          selection: EditorSelection.cursor(movedCaret(st.doc, head, k.key)),
          userEvent: "select.companion",
        });
        break;
      case "backspace": {
        const sel = st.selection.main;
        if (!sel.empty) {
          view.dispatch(st.replaceSelection(""), {
            userEvent: "delete.companion",
          });
          break;
        }
        if (head === 0) break;
        const from = movedCaret(st.doc, head, "left");
        view.dispatch({
          changes: { from, to: head },
          selection: { anchor: from },
          userEvent: "delete.companion",
        });
        break;
      }
      case "esc":
        closeSearchPanel(view);
        break;
      default:
        // A key added to `NAMED_KEYS` does not compile until this switch acts on it.
        k.key satisfies never;
    }
  }
  return true;
}
