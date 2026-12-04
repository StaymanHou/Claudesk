import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { hasBaseRule } from "../../../test-support/cssRule";
import { stripComments } from "../../workspace/prompt/__tests__/stripComments";

// M20 WP2 — the new-project sheet's CSS, BOTH directions (the `projectModelCellRender.test.tsx`
// precedent): every class `NewProjectSheet.tsx` puts in a `className` has a base rule in
// `App.css`, and every `.new-project-sheet*` rule names a class the sheet emits. A class styled
// but never emitted is dead CSS; one emitted but never styled is a no-op that reads as a hook.
// ⚠️ `App.css` is read through `node:fs`, never `?raw` (Vitest processes a CSS `?raw` import).

const SRC = join(process.cwd(), "src");
const sheetSrc = readFileSync(
  join(SRC, "components", "picker", "NewProjectSheet.tsx"),
  "utf8",
);
const css = readFileSync(join(SRC, "App.css"), "utf8");

/** Every class literal in a `className="…"` position, comments stripped first. */
function emittedClasses(): string[] {
  const out = new Set<string>();
  for (const attr of stripComments(sheetSrc).matchAll(
    /className=(?:"([^"]*)"|\{`([^`]*)`\})/g,
  )) {
    for (const c of (attr[1] ?? attr[2] ?? "").split(/\s+/)) {
      if (/^[a-z][a-z0-9-]*$/.test(c)) out.add(c);
    }
  }
  return [...out].sort();
}

describe("the new-project sheet's CSS", () => {
  it("styles every class the sheet emits", () => {
    const emitted = emittedClasses();
    expect(
      emitted.length,
      "the class sweep found suspiciously few classes; it is probably matching nothing",
    ).toBeGreaterThanOrEqual(8);
    for (const cls of emitted) {
      expect(
        hasBaseRule(css, cls),
        `NewProjectSheet.tsx emits "${cls}" but App.css has no base rule for it`,
      ).toBe(true);
    }
  });

  it("every .new-project-sheet* rule names a class the sheet emits (no dead CSS)", () => {
    const styled = new Set(
      [...stripComments(css).matchAll(/\.(new-project-sheet[a-z-]*)/g)].map(
        (m) => m[1],
      ),
    );
    expect(styled.size).toBeGreaterThanOrEqual(6);
    const emitted = new Set(emittedClasses());
    for (const cls of styled) {
      expect(
        emitted.has(cls),
        `App.css styles ".${cls}" but NewProjectSheet.tsx never emits it`,
      ).toBe(true);
    }
  });
});
