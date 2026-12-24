// M21 WP4 — the phone's `scroll {panel: "left"}` (and a right-panel terminal's): what the mouse
// wheel does over that terminal, decided from the terminal's own state. Pure.
//
// ⚠️ Found live (WP4 Phase 2 verify-self): Claude Code with `tui: "fullscreen"` draws in xterm's
// ALTERNATE screen (`buffer.active.type === "alternate"`: no scrollback, `baseY` 0) with mouse
// tracking ON and SGR encoding; with `tui: "default"` it uses the normal buffer (measured
// 2026-12-24, CC 2.1.358). So read the terminal, never the setting. In the alternate screen
// `Terminal.scrollLines` moves nothing; a wheel tick is a mouse event the TUI scrolls itself with.
// So:
//   - normal buffer (a shell)                   → scroll xterm's viewport (`scrollLines`);
//   - alternate screen + mouse tracking         → wheel ticks, written to the PTY (the funnel);
//   - alternate screen, no mouse tracking       → refuse. NEVER arrow keys: in CC, ↑ is the
//     prompt-history recall (seen live), so "scroll" would edit the input.

/** What the terminal reports about itself (xterm's public `buffer`/`modes`, plus the encoding). */
export interface TerminalScrollState {
  bufferType: "normal" | "alternate";
  mouseTracking: "none" | "x10" | "vt200" | "drag" | "any";
  /** xterm's active mouse encoding (`"SGR"`, `"DEFAULT"`, …); `null` when unknown. */
  encoding: string | null;
  rows: number;
  cols: number;
}

export type TerminalScrollPlan =
  | { kind: "viewport" }
  | { kind: "wheel"; bytes: string }
  | { kind: "refuse" };

/** One wheel tick at 1-based cell (`col`, `row`) in `encoding`; `null` for an unsupported one. */
export function wheelTick(
  up: boolean,
  encoding: string | null,
  col: number,
  row: number,
): string | null {
  const button = up ? 64 : 65;
  // xterm reports SGR for CC; an unknown encoding is treated as SGR, the one modern TUIs request.
  if (encoding === null || encoding === "SGR")
    return `\x1b[<${button};${col};${row}M`;
  if (encoding === "DEFAULT") {
    // X10-style: ESC [ M Cb Cx Cy, each offset by 32 (cells ≤ 223 only).
    if (col > 223 || row > 223) return null;
    return `\x1b[M${String.fromCharCode(32 + button, 32 + col, 32 + row)}`;
  }
  return null;
}

/** The plan for scrolling `lines` (negative = up). One wheel tick per line, at the pane's middle. */
export function planTerminalScroll(
  st: TerminalScrollState,
  lines: number,
): TerminalScrollPlan {
  if (lines === 0) return { kind: "viewport" };
  if (st.bufferType === "normal") return { kind: "viewport" };
  if (st.mouseTracking === "none") return { kind: "refuse" };
  const tick = wheelTick(
    lines < 0,
    st.encoding,
    Math.max(1, Math.ceil(st.cols / 2)),
    Math.max(1, Math.ceil(st.rows / 2)),
  );
  if (tick === null) return { kind: "refuse" };
  return { kind: "wheel", bytes: tick.repeat(Math.abs(lines)) };
}
