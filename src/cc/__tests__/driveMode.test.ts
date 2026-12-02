import { describe, it, expect } from "vitest";
import { readFileSync } from "node:fs";
import {
  DRIVE_MODES,
  DRIVE_MODE_LINE_PREFIX,
  DRIVE_MODE_UNSET_LABEL,
  DRIVE_MODE_UNSET_PLACEHOLDER,
  MODEL_LINE_PREFIX,
  cellLines,
  driveModeChanged,
  type DriveMode,
} from "../driveMode";
import { MODEL_UNSET_LABEL } from "../modelOverride";

// M12 WP4c Phase 3 — the pure core: vocabulary, resting labels, gate collapse.
//
// `cellLines` exists so the resting-label rule and the gate-off collapse are ONE asserted
// value rather than four JSX render paths a reader has to simulate in their head. These
// tests are therefore the actual specification of the cell's text — Phase 4's component is
// obliged to render what this returns, and `pickerDriveModeCell`'s own tests assert that it
// does rather than re-deriving the strings.

const LABEL = MODEL_UNSET_LABEL; // "Default"

describe("drive-mode vocabulary", () => {
  it("lists every mode once, most supervision to least", () => {
    expect([...DRIVE_MODES]).toEqual([
      "stepping",
      "orchestrated",
      "autopilot",
      "fsd",
    ]);
    expect(new Set(DRIVE_MODES).size).toBe(DRIVE_MODES.length);
  });

  it("derives the row label from the placeholder rather than hardcoding it", () => {
    // The same indirection `MODEL_UNSET_LABEL` uses, and for the same recorded reason: those
    // two were independent hardcoded strings until code review caught it. Asserting the
    // RELATIONSHIP (prefix + shorter + no paren) rather than re-implementing `.split(" (")`,
    // which would just restate the production line and pass even if it were wrong.
    expect(DRIVE_MODE_PLACEHOLDER_STARTS_WITH_LABEL()).toBe(true);
    expect(DRIVE_MODE_UNSET_LABEL.length).toBeLessThan(
      DRIVE_MODE_UNSET_PLACEHOLDER.length,
    );
    expect(DRIVE_MODE_UNSET_LABEL).not.toContain("(");
  });

  it("labels the unset state 'None', the word the picker row shows", () => {
    expect(DRIVE_MODE_UNSET_LABEL).toBe("None");
  });
});

function DRIVE_MODE_PLACEHOLDER_STARTS_WITH_LABEL(): boolean {
  return DRIVE_MODE_UNSET_PLACEHOLDER.startsWith(DRIVE_MODE_UNSET_LABEL);
}

describe("cellLines — the resting-label table, as one value", () => {
  // The four rows of WBS Verdict (f)'s table, asserted exactly. If a future change alters
  // any cell's text, exactly one of these fails and names which state broke.

  it("gate OFF → ONE line (no drive-mode line); the model line is prefixed (F-b)", () => {
    // The operator's decision (2026-08-10): with workflow features off, this cell must be
    // what it always was — not a reserved empty second line, not a disabled mode line.
    expect(cellLines(null, null, false, LABEL, true)).toEqual([
      { kind: "model", text: "Model: Default", isUnset: true },
    ]);
    expect(cellLines("opus", null, false, LABEL, true)).toEqual([
      { kind: "model", text: "Model: opus", isUnset: false },
    ]);
  });

  it("gate OFF drops the mode line even when a mode IS persisted", () => {
    // The value survives on disk (so re-enabling restores it) but must not be rendered —
    // the seam contract is "must not exist when off", not "must be empty when off".
    const lines = cellLines("opus", "autopilot", false, LABEL, true);
    expect(lines).toHaveLength(1);
    expect(lines.map((l) => l.kind)).not.toContain("driveMode");
    expect(JSON.stringify(lines)).not.toContain("autopilot");
  });

  it("gate ON, neither set → both lines LABELLED", () => {
    expect(cellLines(null, null, true, LABEL, true)).toEqual([
      { kind: "model", text: "Model: Default", isUnset: true },
      { kind: "driveMode", text: "Drive Mode: None", isUnset: true },
    ]);
  });

  it("gate ON, both set → the model line prefixed, the drive-mode line bare", () => {
    // F-b (operator 2026-09-24): the model line is ALWAYS prefixed now that a Profile: line
    // sits above it; the drive-mode line keeps its label-only-when-unset rule.
    expect(cellLines("opus", "autopilot", true, LABEL, true)).toEqual([
      { kind: "model", text: "Model: opus", isUnset: false },
      { kind: "driveMode", text: "autopilot", isUnset: false },
    ]);
  });

  it("gate ON, mixed → labels the unset line only (mixed rows are legitimate)", () => {
    expect(cellLines("opus", null, true, LABEL, true)).toEqual([
      { kind: "model", text: "Model: opus", isUnset: false },
      { kind: "driveMode", text: "Drive Mode: None", isUnset: true },
    ]);
    expect(cellLines(null, "fsd", true, LABEL, true)).toEqual([
      { kind: "model", text: "Model: Default", isUnset: true },
      { kind: "driveMode", text: "fsd", isUnset: false },
    ]);
  });

  it("renders every mode as its bare wire string", () => {
    // Guards against a display-name mapping creeping in: the row shows the wire value, which
    // is also the word the operator types at the workflow prompt.
    for (const mode of DRIVE_MODES) {
      const [, modeLine] = cellLines("opus", mode, true, LABEL, true);
      expect(modeLine.text).toBe(mode);
      expect(modeLine.isUnset).toBe(false);
    }
  });

  it("keeps the model line first — the order Verdict (f) chose", () => {
    // Option 2 stacks model OVER drive mode inside the existing column. Order is asserted as
    // a value so a reorder is a deliberate edit here, not a silent UI change.
    expect(cellLines(null, null, true, LABEL, true).map((l) => l.kind)).toEqual(
      ["model", "driveMode"],
    );
  });

  it("uses the prefixes from ONE place, not inlined per render site", () => {
    // Ties the rendered text to the exported constants. If someone inlines "Model: " at a
    // render site and later edits the constant, this catches the divergence.
    const [modelLine, modeLine] = cellLines(null, null, true, LABEL, true);
    expect(modelLine.text.startsWith(MODEL_LINE_PREFIX)).toBe(true);
    expect(modeLine.text.startsWith(DRIVE_MODE_LINE_PREFIX)).toBe(true);
  });

  it("takes the model's unset label as a PARAMETER, not by importing it", () => {
    // Keeps the two features decoupled — this module must not import `modelOverride.ts` to
    // read one constant. Proven by passing a value the real constant never has.
    const [modelLine] = cellLines(null, null, true, "SENTINEL", true);
    expect(modelLine.text).toBe("Model: SENTINEL");
  });

  // M19 WP4 — an agent without the `modelOverride` cap (`agy`, or an unknown agent) has NO model
  // line, gate ON or OFF; the drive-mode line still follows the gate alone.
  it("modelOverride false drops the model line and nothing else", () => {
    expect(cellLines("opus", null, false, LABEL, false)).toEqual([]);
    expect(cellLines("opus", "fsd", true, LABEL, false)).toEqual([
      { kind: "driveMode", text: "fsd", isUnset: false },
    ]);
    expect(
      cellLines(null, null, true, LABEL, false).map((l) => l.kind),
    ).toEqual(["driveMode"]);
  });
});

describe("driveModeChanged — suppresses redundant whole-file writes", () => {
  it("is false when the value is unchanged, both set and unset", () => {
    // Every `projects.json` write is a whole-file read-modify-write
    // (`SURFACE-2026-08-03-PROJECTS-JSON-WRITERS-ARE-WHOLE-FILE-RMW`), so a no-op commit is
    // worth suppressing rather than shrugging at.
    expect(driveModeChanged("autopilot", "autopilot")).toBe(false);
    expect(driveModeChanged(null, null)).toBe(false);
  });

  it("is true across every real transition, including set→unset", () => {
    expect(driveModeChanged("autopilot", null)).toBe(true);
    expect(driveModeChanged(null, "autopilot")).toBe(true);
    expect(driveModeChanged("fsd", "autopilot")).toBe(true);
  });
});

// Compile-time: the runtime list cannot drift from the union.
const _exhaustive: readonly DriveMode[] = DRIVE_MODES;
void _exhaustive;

// ─────────────────────────────────────────────────────────────────────────────
// M13.5 WP5 verify-codify — the arch doc must name every drive-mode wire string.
//
// ⚠️ WHY: at the M13.5 cycle close, THREE of the four spellings — `stepping`,
// `orchestrated`, `fsd` — appeared NOWHERE in `arch/session-resumption.md`, the doc that
// `arch.md` designates as the authority on drive mode. Only `autopilot` was present, and
// only incidentally. These are exactly the strings CLAUDE.md flags as load-bearing: a wrong
// guess (`full-autopilot` / `step-by-step`) fails serde on read and takes the WHOLE project
// list down, so a reader who reconstructs the vocabulary from the authoritative doc gets an
// incomplete set and no warning.
//
// ⚠️ THIS GUARD'S SHAPE DOES NOT GENERALIZE, AND THAT WAS CHECKED RATHER THAN ASSUMED.
// The sibling guard in `status_broadcaster` works because `WorkspaceState` is a CLOSED enum
// to anchor on. The same cycle's other two resynced docs have no such anchor — WP1's window
// -state work is a plugin registration policy (pure fns, no variant list) and WP3's
// `turnMarkers` exposes a shape, not a variant set. Writing "assert some string appears in
// some doc" for those would pass on prose that says the OPPOSITE, which is the
// guard-that-checks-nothing shape. `DRIVE_MODES` is a real closed set, so this one bites.
//
// Read via `node:fs`, the convention this file's sibling `driveModeIpc.test.ts` settled on
// for files outside the Vite graph.
// ─────────────────────────────────────────────────────────────────────────────
describe("arch/session-resumption.md names every drive-mode wire string", () => {
  const archDoc = readFileSync(
    new URL(
      "../../../workflow-system/product/arch/session-resumption.md",
      import.meta.url,
    ),
    "utf8",
  );

  it("is not vacuous — the doc loaded, is the right one, and is not truncated", () => {
    // ⚠️ A HEAD ANCHOR CANNOT SEE TRUNCATION — truncation eats the TAIL. Pin one section
    // near the top and one near the bottom, so a file cut in half satisfies the first and
    // fails the second. This replaces a bare `length > 5_000` byte threshold, which was the
    // wrong instrument: the number was underived (this doc is ~29 KB, so 5 KB was ~6× slack
    // and would sail past a gut-to-20%), and an unexplained numeric threshold is the shape a
    // future reader LOWERS on first failure rather than investigates.
    expect(archDoc).toContain("### The drive-mode signal");
    expect(
      archDoc,
      "arch/session-resumption.md is TRUNCATED — its last section is missing (a head-only " +
        "check would have passed this). Do not relax the assertions below to compensate.",
    ).toContain("### Verification method banked here");
  });

  // ⚠️ ANCHORED TO THE TABLE ROW, NOT THE BARE WORD — and the difference is not theoretical.
  // `stepping`, `orchestrated` and `fsd` each occur exactly once in this doc, so a bare
  // `toContain(mode)` happens to be decisive for them. **`autopilot` occurs 4×**, three of
  // them incidental prose elsewhere in the file — so that one arm would have SURVIVED
  // deletion of the very vocabulary table it exists to protect. Because the arms are
  // generated by `it.each`, that asymmetry was invisible: three arms would die under
  // mutation and one would not, and nothing in the output says which.
  //
  // ⚠️ The row prefix (mode + its numbered label) was `grep -c`'d before being relied on:
  // each occurs exactly ONCE. The bare `| \`autopilot\` |` cell is NOT unique either — it
  // also appears in the picker-cell state table further down, which is why the anchor
  // carries the mode NUMBER rather than just the cell.
  const VOCABULARY_ROW: Record<DriveMode, string> = {
    stepping: "| `stepping` | 1 — Stepping |",
    orchestrated: "| `orchestrated` | 2 — Orchestrated |",
    autopilot: "| `autopilot` | 3 — Autopilot |",
    fsd: "| `fsd` | 4 — FSD |",
  };

  it.each(DRIVE_MODES)(
    "names the `%s` wire string in its vocabulary row",
    (mode) => {
      expect(
        archDoc,
        `arch/session-resumption.md no longer carries the vocabulary row for the drive mode ` +
          `"${mode}". It is the authority on drive mode, so a reader reconstructing the ` +
          `vocabulary from it must get all four — and a wrong guess (\`full-autopilot\`, ` +
          `\`step-by-step\`) fails serde on read and takes the whole project list down. ` +
          `Restore the row; do not weaken this to a bare-word search, which passes on ` +
          `incidental prose.`,
      ).toContain(VOCABULARY_ROW[mode]);
    },
  );
});
