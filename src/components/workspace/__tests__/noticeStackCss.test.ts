import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";

// paydown-2026-12-24 WP6 — the notice stack is a column as wide as its widest row, over the pane.
// Its empty space must let clicks through, and its rows must not. jsdom has no hit testing, so the
// pair is pinned at its source; the behaviour was checked live with `document.elementFromPoint`.
// ⚠️ `App.css` is read through `node:fs`, never `?raw` (Vitest processes a CSS `?raw` import).

const css = readFileSync(join(process.cwd(), "src", "App.css"), "utf8").replace(
  /\/\*[\s\S]*?\*\//g,
  "",
);

/** `pointer-events` in the one rule whose whole selector is `selector`. */
function pointerEvents(selector: string): string | undefined {
  const rules = [...css.matchAll(/([^{}]+)\{([^{}]*)\}/g)].filter(
    (m) => m[1].trim() === selector,
  );
  expect(rules, selector).toHaveLength(1);
  return rules[0][2].match(/pointer-events:\s*([a-z]+)/)?.[1];
}

describe("the workspace notice stack", () => {
  it("lets clicks through its empty space and takes them on its rows", () => {
    expect(pointerEvents(".workspace-inject-toasts")).toBe("none");
    expect(pointerEvents(".workspace-inject-toast")).toBe("auto");
  });
});
