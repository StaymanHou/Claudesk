import { describe, expect, it } from "vitest";
import { Text } from "@codemirror/state";
import { VT_KEYS, vtBytes, vtPayload } from "../keyBytes";
import { movedCaret } from "../promptEdits";
import { encodeBase64 } from "../../cc/bridge";

// M21 WP4 Phase 2 — the two pure halves of the phone's `keys`.
//
// `vtBytes` is pinned BYTE FOR BYTE: it is a custom payload builder for `injectCommand`, and that
// funnel's contract is that a caller owning its bytes pins them in its own test.

describe("vtBytes", () => {
  it("maps every named key to the exact byte a VT terminal receives", () => {
    expect(VT_KEYS).toEqual({
      up: "\x1b[A",
      down: "\x1b[B",
      right: "\x1b[C",
      left: "\x1b[D",
      enter: "\r",
      esc: "\x1b",
      tab: "\t",
      backspace: "\x7f",
    });
  });

  it("keeps the order and writes text tokens as themselves (UTF-8 via the payload)", () => {
    const bytes = vtBytes([
      { key: "down" },
      { key: "down" },
      { key: "enter" },
      { text: "中" },
      { text: "2" },
    ]);
    expect(bytes).toBe("\x1b[B\x1b[B\r中2");
    expect(vtPayload(bytes!)()).toBe(encodeBase64("\x1b[B\x1b[B\r中2"));
  });

  it("an unknown named key is refused, not guessed", () => {
    expect(vtBytes([{ key: "pageup" }])).toBeNull();
  });
});

describe("movedCaret (layout-free)", () => {
  const doc = Text.of(["ab😀c", "xy", "longer line"]);
  // offsets: line 1 = 0..5 ("ab" 2, "😀" 2 code units, "c" 1), "\n" at 5; line 2 = 6..8; line 3 = 9..20

  it("left/right step a whole grapheme cluster, not half a surrogate pair", () => {
    expect(movedCaret(doc, 2, "right")).toBe(4);
    expect(movedCaret(doc, 4, "left")).toBe(2);
  });

  it("left/right cross the line break and stop at the ends", () => {
    expect(movedCaret(doc, 5, "right")).toBe(6);
    expect(movedCaret(doc, 6, "left")).toBe(5);
    expect(movedCaret(doc, 0, "left")).toBe(0);
    expect(movedCaret(doc, doc.length, "right")).toBe(doc.length);
  });

  it("up/down keep the column, clamped to a shorter line, and stop at the first/last line", () => {
    expect(movedCaret(doc, 9 + 7, "up")).toBe(6 + 2); // col 7 → "xy" has 2
    expect(movedCaret(doc, 6 + 1, "down")).toBe(9 + 1);
    expect(movedCaret(doc, 1, "up")).toBe(0);
    expect(movedCaret(doc, 9 + 3, "down")).toBe(doc.length);
  });
});
