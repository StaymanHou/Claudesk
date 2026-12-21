import { describe, expect, it } from "vitest";
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

// M21 WP5 (the WP4 review MAJOR "the picker's visible rows derived twice"): operator decision Q1
// is ONE selection model, so the rows the Mac's ↑/↓/⏎ walk and the rows the phone's `picker`
// walks must be ONE derivation. Two identical derivations behave identically today (a behaviour
// test cannot tell them apart: an equivalent mutant), and drift only once one of them changes.
// So this is a SOURCE question, guarded at the source: the picker filters and orders its rows in
// exactly one place.

const SRC = fileURLToPath(new URL("../ProjectPicker.tsx", import.meta.url));

/** The source with `//` and `/* … *\/` comments removed, so a comment naming a call never counts. */
function code(): string {
  return readFileSync(SRC, "utf8")
    .replace(/\/\*[\s\S]*?\*\//g, "")
    .replace(/(^|[^:])\/\/.*$/gm, "$1");
}

/** Call sites of `fn` (its own `function fn(` definition is not a call). */
const calls = (src: string, fn: string) =>
  src.split(`${fn}(`).length - src.split(`function ${fn}(`).length;

describe("the picker derives its visible rows once", () => {
  it("calls orderPickerRows( and matchesFilter( exactly once each", () => {
    const src = code();
    // Positive control: the file was read and the import is there.
    expect(src).toContain('from "./pickerOrder"');
    expect(calls(src, "orderPickerRows")).toBe(1);
    expect(calls(src, "matchesFilter")).toBe(1);
  });

  it("the phone's handle reads the shared list, not its own", () => {
    const src = code();
    expect(src).toMatch(/paths:\s*rows\.list\.map\(/);
    expect(src).toMatch(/const rowList = rows\.list;/);
  });
});
