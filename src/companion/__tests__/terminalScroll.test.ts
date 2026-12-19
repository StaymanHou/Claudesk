import { describe, expect, it } from "vitest";
import { planTerminalScroll, wheelTick } from "../terminalScroll";

// M21 WP4 Phase 2 (F9b) — what the phone's left scroll does, from the terminal's own state. The
// CC case is the one found live: alternate screen, mouse tracking "any", SGR encoding.

const CC = {
  bufferType: "alternate",
  mouseTracking: "any",
  encoding: "SGR",
  rows: 40,
  cols: 120,
} as const;

describe("planTerminalScroll", () => {
  it("a normal buffer (a shell) scrolls xterm's own viewport", () => {
    expect(planTerminalScroll({ ...CC, bufferType: "normal" }, -20)).toEqual({
      kind: "viewport",
    });
  });

  it("CC (alternate screen + mouse tracking): one SGR wheel tick per line, at the pane's middle", () => {
    expect(planTerminalScroll(CC, -2)).toEqual({
      kind: "wheel",
      bytes: "\x1b[<64;60;20M\x1b[<64;60;20M",
    });
    expect(planTerminalScroll(CC, 1)).toEqual({
      kind: "wheel",
      bytes: "\x1b[<65;60;20M",
    });
  });

  it("an alternate screen WITHOUT mouse tracking is refused: never arrow keys (↑ is CC's history)", () => {
    expect(planTerminalScroll({ ...CC, mouseTracking: "none" }, -5)).toEqual({
      kind: "refuse",
    });
  });

  it("the X10 (DEFAULT) encoding, and an unsupported one", () => {
    expect(wheelTick(true, "DEFAULT", 1, 1)).toBe("\x1b[M`!!");
    expect(wheelTick(true, "URXVT", 1, 1)).toBeNull();
    expect(planTerminalScroll({ ...CC, encoding: "URXVT" }, 3)).toEqual({
      kind: "refuse",
    });
  });
});
