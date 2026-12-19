import { describe, expect, it } from "vitest";
import { clampHighlight, moveHighlight } from "../pickerHighlight";

describe("pickerHighlight (M21 WP4)", () => {
  it("moves by delta, clamped to the list, no wrap", () => {
    expect(moveHighlight(0, 1, 3)).toBe(1);
    expect(moveHighlight(2, 1, 3)).toBe(2);
    expect(moveHighlight(0, -1, 3)).toBe(0);
  });

  it("a narrowed list pulls the index back in range before moving", () => {
    expect(clampHighlight(5, 2)).toBe(1);
    expect(moveHighlight(5, -1, 2)).toBe(0);
  });

  it("an empty list is index 0", () => {
    expect(clampHighlight(3, 0)).toBe(0);
    expect(moveHighlight(3, 1, 0)).toBe(0);
  });
});
