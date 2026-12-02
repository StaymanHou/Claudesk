import { describe, expect, it } from "vitest";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, relative, resolve, sep } from "node:path";
import * as ts from "typescript";
import { AGENT_AGY, AGENT_CLAUDE } from "../agentCaps";

// M19 WP2 — the CALLER guard for the agent caps funnel (`arch/agent-clis.md` §F).
//
// ═══════════════════════════════════════════════════════════════════════════════════════════
// WHAT IT ENFORCES: CONFINEMENT, NOT "NO COMPARISON"
//
// The funnel rule is "every call site asks `agentCaps` / `agent_caps`, never the agent value".
// A guard that looks for COMPARISON forms is hopeless: `===`, `!==`, `switch`/`case`,
// `includes`, `Set.has`, a lookup object keyed by the value; in Rust `==`, `matches!`, a match
// arm, `if let`. Each missing form silently makes "0 findings" meaningless. So this guard bans
// the agents' VALUES and NAMES themselves outside the funnel modules, for BOTH agents:
//
//   TS   (production `src/**/*.ts(x)`, except `src/state/agentCaps.ts`): no string literal,
//        no-substitution template literal or JSX text equal to either agent's wire value, and
//        no reference to `AGENT_AGY` / `AGENT_CLAUDE`. Found by the TypeScript PARSER, so a
//        comment mentioning an agent never counts and a literal is never missed.
//   Rust (production `src-tauri/src/**/*.rs`, except `src-tauri/src/agent/`): no string
//        literal equal to the non-Claude wire value (plain or raw), and no `Agy` / `Claude` /
//        `AGENT_AGY` / `AGENT_CLAUDE` / `AGY_CAPS` / `CLAUDE_CAPS` identifier (searched with
//        literal contents blanked, so "Claude Code" in a message is not an identifier).
//        Comments are stripped by a small lexer; `#[cfg(test)]` items are removed by
//        brace-matching on a copy with string contents blanked.
//
// ⚠️ WHY BOTH SIDES (WP3 Phase 1; WP2 review MAJOR). WP2 banned only the non-Claude side and
// called that complete. It was not: with two agents, `agent != Agent::Claude` means exactly
// "is agy", and production already used that shape outside the funnel (`config_store`'s
// absent-means-Claude read and write). That encoding moved into `Agent::from_stored` /
// `Agent::to_stored`, and the Claude side is now banned too.
//
// ⚠️ NOT A COMPLETE PREDICATE, and it does not claim to be. What it still cannot see:
//   - comparing two `Agent` values (`a == b`) where neither side is spelled out;
//   - indexing `Agent::ALL` / `AGENTS` (`Agent::ALL[1]`) or iterating it to pick one;
//   - the Rust `"claude"` LITERAL, deliberately unbanned: outside the funnel it has non-agent
//     meanings (the adjudicator always runs `claude`; the remote preflight probes for it);
//   - a value smuggled through another type (an `Agent` turned into a string by `as_wire()` and
//     compared to a literal built some other way).
// Each is a deliberate act rather than the natural "skip X unless Claude" a reviewer would
// write, which is the shape this guard exists to stop.
//
// Consequence, on purpose: per-agent DATA that is not a capability (the binary name, the exit
// command, a display label, the `<select>` options) lives in the funnel modules too, as an
// `Agent` method or an `agentCaps.ts` export.
//
// Test code is exempt (it must construct the value to test anything). The exemption is by
// file name (`__tests__/`, `*.test.*`, a Rust `tests.rs` or `tests/` dir) and by `#[cfg(test)]`.
//
// ⚠️ Every subject is mutation-proven by the "the detector itself" block below, which feeds
// planted sources through the SAME functions the tree scan uses. Ask of any change here:
// could this pass if the code it names were deleted?
// ═══════════════════════════════════════════════════════════════════════════════════════════

const REPO = resolve(__dirname, "../../..");
const TS_ROOT = join(REPO, "src");
const RS_ROOT = join(REPO, "src-tauri", "src");
const TS_FUNNEL = join(TS_ROOT, "state", "agentCaps.ts");
const RS_FUNNEL_DIR = join(RS_ROOT, "agent") + sep;

function walk(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const p = join(dir, name);
    if (statSync(p).isDirectory()) walk(p, out);
    else out.push(p);
  }
  return out;
}

// ── TypeScript ──────────────────────────────────────────────────────────────────────────────

function isTsTestFile(p: string): boolean {
  return p.includes(`${sep}__tests__${sep}`) || /\.test\.tsx?$/.test(p);
}

/**
 * BOTH agents' wire values and consts are banned (WP3 Phase 1, closing the WP2 review MAJOR):
 * with two agents, `agent !== "claude"` means exactly "is agy", so banning only the non-Claude
 * side let the commonest ad-hoc check through. Today no production TS outside the funnel
 * contains the `"claude"` literal at all, so the ban costs nothing.
 */
const TS_BANNED_VALUES: readonly string[] = [AGENT_AGY, AGENT_CLAUDE];
const TS_BANNED_IDENTS: readonly string[] = ["AGENT_AGY", "AGENT_CLAUDE"];

/** Every banned occurrence in one TS/TSX source, as `line: what`. */
export function tsFindings(fileName: string, text: string): string[] {
  const sf = ts.createSourceFile(
    fileName,
    text,
    ts.ScriptTarget.Latest,
    true,
    fileName.endsWith(".tsx") ? ts.ScriptKind.TSX : ts.ScriptKind.TS,
  );
  const found: string[] = [];
  const at = (n: ts.Node) =>
    sf.getLineAndCharacterOfPosition(n.getStart(sf)).line + 1;
  const visit = (n: ts.Node): void => {
    if (
      (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) &&
      TS_BANNED_VALUES.includes(n.text)
    ) {
      found.push(`${at(n)}: literal ${JSON.stringify(n.text)}`);
    } else if (ts.isJsxText(n) && TS_BANNED_VALUES.includes(n.text.trim())) {
      found.push(`${at(n)}: JSX text ${JSON.stringify(n.text.trim())}`);
    } else if (ts.isIdentifier(n) && TS_BANNED_IDENTS.includes(n.text)) {
      found.push(`${at(n)}: identifier ${n.text}`);
    }
    ts.forEachChild(n, visit);
  };
  visit(sf);
  return found;
}

// ── Rust ────────────────────────────────────────────────────────────────────────────────────

/**
 * Lex Rust once into two same-length copies: `code` (comments → spaces, literals kept) and
 * `blank` (comments AND literal contents → spaces), so brace matching is never fooled by a
 * `{` inside a string. Newlines are kept in both, so line numbers survive.
 */
export function lexRust(src: string): { code: string; blank: string } {
  const code = src.split("");
  const blank = src.split("");
  const wipe = (from: number, to: number, both: boolean) => {
    for (let k = from; k < to; k++) {
      if (src[k] === "\n") continue;
      blank[k] = " ";
      if (both) code[k] = " ";
    }
  };
  let i = 0;
  while (i < src.length) {
    const c = src[i];
    const next = src[i + 1];
    if (c === "/" && next === "/") {
      const end = src.indexOf("\n", i);
      const stop = end === -1 ? src.length : end;
      wipe(i, stop, true);
      i = stop;
    } else if (c === "/" && next === "*") {
      let depth = 1;
      let j = i + 2;
      while (j < src.length && depth > 0) {
        if (src[j] === "/" && src[j + 1] === "*") {
          depth++;
          j += 2;
        } else if (src[j] === "*" && src[j + 1] === "/") {
          depth--;
          j += 2;
        } else j++;
      }
      wipe(i, j, true);
      i = j;
    } else if (
      (c === "r" || (c === "b" && next === "r")) &&
      !/[A-Za-z0-9_]/.test(src[i - 1] ?? "") &&
      /^b?r#*"/.test(src.slice(i, i + 40))
    ) {
      const head = /^b?r(#*)"/.exec(src.slice(i))!;
      const close = `"${head[1]}`;
      const end = src.indexOf(close, i + head[0].length);
      const stop = end === -1 ? src.length : end + close.length;
      wipe(i + head[0].length, stop - close.length, false);
      i = stop;
    } else if (c === '"') {
      let j = i + 1;
      while (j < src.length && src[j] !== '"') j += src[j] === "\\" ? 2 : 1;
      wipe(i + 1, j, false);
      i = j + 1;
    } else if (c === "'") {
      // A char literal ('x', '\n', '\u{..}', '"') vs a lifetime ('a): a char literal closes.
      const m = /^'(\\(u\{[0-9a-fA-F]+\}|x[0-9a-fA-F]{2}|.)|[^\\'])'/.exec(
        src.slice(i, i + 14),
      );
      if (m) {
        wipe(i + 1, i + m[0].length - 1, false);
        i += m[0].length;
      } else i++;
    } else i++;
  }
  return { code: code.join(""), blank: blank.join("") };
}

/** Blank every `#[cfg(test)]` item (a `mod`/`fn`/`impl`/`use`, to its `;` or matching `}`). */
export function stripCfgTest(code: string, blank: string): string {
  const out = code.split("");
  const re = /#\[cfg\(test\)\]/g;
  let m: RegExpExecArray | null;
  while ((m = re.exec(blank)) !== null) {
    let j = m.index + m[0].length;
    let depth = 0;
    let end = blank.length;
    for (; j < blank.length; j++) {
      const ch = blank[j];
      if (ch === "[" || ch === "(") depth++;
      else if (ch === "]" || ch === ")") depth--;
      else if (ch === ";" && depth === 0) {
        end = j + 1;
        break;
      } else if (ch === "{" && depth === 0) {
        let braces = 0;
        for (; j < blank.length; j++) {
          if (blank[j] === "{") braces++;
          else if (blank[j] === "}" && --braces === 0) break;
        }
        end = j + 1;
        break;
      }
    }
    for (let k = m.index; k < end; k++) if (out[k] !== "\n") out[k] = " ";
    re.lastIndex = end;
  }
  return out.join("");
}

/**
 * Both agents' variant and consts (WP3 Phase 1): `agent != Agent::Claude` / `matches!(a,
 * Agent::Claude)` / a `Agent::Claude => …, _ => …` arm all mean "is the other agent". Matched
 * on the copy with literal CONTENTS blanked, so "Claude Code" in a user-facing message is not an
 * identifier. ⚠️ The Rust `"claude"` LITERAL is deliberately NOT banned: it has non-agent
 * meanings outside the funnel (the adjudicator always runs `claude`, the remote preflight probes
 * for it), so banning it would ban unrelated code.
 */
const RS_BANNED_IDENTS = [
  "Agy",
  "AGENT_AGY",
  "AGY_CAPS",
  "Claude",
  "AGENT_CLAUDE",
  "CLAUDE_CAPS",
];

/** Every banned occurrence in one production Rust source, as `line: what`. */
export function rsFindings(text: string): string[] {
  const { code, blank } = lexRust(text);
  const prod = stripCfgTest(code, blank);
  // Identifiers are searched with literal contents blanked too, so a message's words never count.
  const prodIdents = stripCfgTest(blank, blank);
  const found: string[] = [];
  const lineOf = (idx: number) => prod.slice(0, idx).split("\n").length;
  const literal = new RegExp(
    `\\bb?r?(#*)"${AGENT_AGY}"\\1|"${AGENT_AGY}"`,
    "g",
  );
  for (const m of prod.matchAll(literal)) {
    found.push(`${lineOf(m.index!)}: literal ${m[0]}`);
  }
  for (const id of RS_BANNED_IDENTS) {
    for (const m of prodIdents.matchAll(new RegExp(`\\b${id}\\b`, "g"))) {
      found.push(`${lineOf(m.index!)}: identifier ${id}`);
    }
  }
  return found;
}

function isRsTestFile(p: string): boolean {
  return p.endsWith(`${sep}tests.rs`) || p.includes(`${sep}tests${sep}`);
}

// ── The tree scan ───────────────────────────────────────────────────────────────────────────

describe("the agent caps funnel — caller guard over the real tree", () => {
  const tsFiles = walk(TS_ROOT).filter(
    (p) => /\.tsx?$/.test(p) && !p.endsWith(".d.ts") && !isTsTestFile(p),
  );
  const rsFiles = walk(RS_ROOT).filter(
    (p) => p.endsWith(".rs") && !isRsTestFile(p),
  );

  it("scans a real tree (non-vacuity)", () => {
    expect(tsFiles.length).toBeGreaterThan(100);
    expect(rsFiles.length).toBeGreaterThan(50);
    expect(tsFiles).toContain(TS_FUNNEL);
    expect(rsFiles).toContain(join(RS_FUNNEL_DIR, "mod.rs"));
  });

  it("the funnel modules themselves DO contain the value (the detectors can see it)", () => {
    // Positive control on the real files: if the detectors went blind, the funnel would read
    // clean too, and the exemption below would be hiding nothing.
    expect(
      tsFindings(TS_FUNNEL, readFileSync(TS_FUNNEL, "utf8")).length,
    ).toBeGreaterThan(0);
    const rsFunnel = join(RS_FUNNEL_DIR, "mod.rs");
    expect(rsFindings(readFileSync(rsFunnel, "utf8")).length).toBeGreaterThan(
      0,
    );
  });

  it("no production TS file outside agentCaps.ts names an agent", () => {
    const offenders = tsFiles
      .filter((p) => p !== TS_FUNNEL)
      .flatMap((p) =>
        tsFindings(p, readFileSync(p, "utf8")).map(
          (f) => `${relative(REPO, p)}:${f}`,
        ),
      );
    expect(
      offenders,
      "ask agentCaps(agent) instead of comparing the agent; per-agent data belongs in " +
        "src/state/agentCaps.ts",
    ).toEqual([]);
  });

  it("no production Rust file outside agent/ names an agent", () => {
    const offenders = rsFiles
      .filter((p) => !p.startsWith(RS_FUNNEL_DIR))
      .flatMap((p) =>
        rsFindings(readFileSync(p, "utf8")).map(
          (f) => `${relative(REPO, p)}:${f}`,
        ),
      );
    expect(
      offenders,
      "ask agent_caps(agent) instead of matching the agent; per-agent data belongs on " +
        "`Agent` in src-tauri/src/agent/",
    ).toEqual([]);
  });
});

// ── The detector itself: each subject planted, each exemption checked ──────────────────────

describe("the detector itself (mutation proof, per subject)", () => {
  const V = AGENT_AGY;

  it.each([
    ["=== comparison", `if (agent === "${V}") go();`],
    ["!== comparison", `if (agent !== '${V}') go();`],
    ["template literal", "const x = agent === `" + V + "`;"],
    ["switch case", `switch (a) { case "${V}": break; }`],
    ["includes", `["${V}"].includes(a);`],
    ["object key lookup", `const t = { "${V}": 1 }[a];`],
    ["literal type", `type A = "${V}";`],
    [
      "the AGENT_AGY const",
      `import { AGENT_AGY } from "x"; if (a === AGENT_AGY) go();`,
    ],
    // WP3 Phase 1 — the Claude side, which WP2 let through.
    ["!== the Claude literal", `if (agent !== "claude") go();`],
    ["=== the Claude literal", `const isOther = agent === 'claude' ? 0 : 1;`],
    [
      "the AGENT_CLAUDE const",
      `import { AGENT_CLAUDE } from "x"; if (a !== AGENT_CLAUDE) go();`,
    ],
    [
      "switch case on Claude",
      `switch (a) { case "claude": break; default: go(); }`,
    ],
  ])("TS: flags %s", (_, src) => {
    expect(tsFindings("plant.ts", src)).not.toEqual([]);
  });

  it("TS: flags JSX text and a JSX attribute", () => {
    expect(
      tsFindings("plant.tsx", `const e = <option>${V}</option>;`),
    ).not.toEqual([]);
    expect(
      tsFindings("plant.tsx", `const e = <option value="${V}" />;`),
    ).not.toEqual([]);
  });

  it("TS: ignores comments and a longer string", () => {
    expect(
      tsFindings(
        "ok.ts",
        `// if (agent === "${V}")\n/* "${V}" */ const x = 1;`,
      ),
    ).toEqual([]);
    expect(tsFindings("ok.ts", `const s = "the ${V} row";`)).toEqual([]);
  });

  it.each([
    ["== comparison", `fn f(a: &str) -> bool { a == "${V}" }`],
    [
      "match arm on the string",
      `fn f(a: &str) { match a { "${V}" => {}, _ => {} } }`,
    ],
    ["raw string", `fn f(a: &str) -> bool { a == r#"${V}"# }`],
    [
      "match arm on the variant",
      `fn f(a: Agent) { match a { Agent::Agy => {}, _ => {} } }`,
    ],
    ["matches!", `fn f(a: Agent) -> bool { matches!(a, Agent::Agy) }`],
    [
      "a glob-imported variant",
      `use Agent::*; fn f(a: Agent) -> bool { a == Agy }`,
    ],
    [
      "the AGENT_AGY const",
      `fn f(a: &str) -> bool { a == crate::agent::AGENT_AGY }`,
    ],
    ["the AGY_CAPS const", `fn f() -> AgentCaps { crate::agent::AGY_CAPS }`],
    // WP3 Phase 1 — the Claude side, which WP2 let through.
    ["!= Agent::Claude", `fn f(a: Agent) -> bool { a != Agent::Claude }`],
    [
      "matches! Agent::Claude",
      `fn f(a: Agent) -> bool { !matches!(a, Agent::Claude) }`,
    ],
    [
      "a Claude match arm with a wildcard",
      `fn f(a: Agent) -> u8 { match a { Agent::Claude => 0, _ => 1 } }`,
    ],
    ["if let Agent::Claude", `fn f(a: Agent) { if let Agent::Claude = a { } }`],
    [
      "a glob-imported Claude variant",
      `use Agent::*; fn f(a: Agent) -> bool { a != Claude }`,
    ],
    [
      "the AGENT_CLAUDE const",
      `fn f(a: &str) -> bool { a != crate::agent::AGENT_CLAUDE }`,
    ],
    [
      "the CLAUDE_CAPS const",
      `fn f() -> AgentCaps { crate::agent::CLAUDE_CAPS }`,
    ],
  ])("Rust: flags %s", (_, src) => {
    expect(rsFindings(src)).not.toEqual([]);
  });

  it("Rust: ignores comments, doc comments and a longer string", () => {
    expect(
      rsFindings(
        `// a == "${V}"\n/// Agent::Agy\n/* Agy /* nested */ "${V}" */ fn f() {}`,
      ),
    ).toEqual([]);
    expect(rsFindings(`fn f() -> &'static str { "the ${V} row" }`)).toEqual([]);
  });

  it("Rust: a banned word inside a string literal is not an identifier", () => {
    // "Claude Code" appears in many user-facing messages; only code identifiers count.
    expect(
      rsFindings(`fn f() -> &'static str { "Claude Code was not found" }`),
    ).toEqual([]);
    expect(
      rsFindings(`fn f() -> &'static str { r#"Agy and Claude"# }`),
    ).toEqual([]);
    // ...while the same word as code right after such a string still counts.
    expect(
      rsFindings(
        `fn f(a: Agent) -> bool { let _m = "Claude"; a != Agent::Claude }`,
      ),
    ).toHaveLength(1);
  });

  it("Rust: the Claude LITERAL is not banned (it has non-agent uses outside the funnel)", () => {
    expect(rsFindings(`fn f() -> Command { Command::new("claude") }`)).toEqual(
      [],
    );
  });

  it("Rust: exempts #[cfg(test)] items but still sees code after them", () => {
    const testMod = `#[cfg(test)]\nmod tests {\n  fn t() { let _ = Agent::Agy; let _ = "${V}"; let _ = "}"; }\n}\n`;
    expect(rsFindings(`fn f() {}\n${testMod}`)).toEqual([]);
    expect(
      rsFindings(
        `#[cfg(test)]\nfn helper() -> Agent { Agent::Agy }\nfn f() {}`,
      ),
    ).toEqual([]);
    // ⚠️ The brace matcher must not end the test block at the "}" inside a string, and must
    // not swallow production code that follows it.
    const after = rsFindings(`${testMod}fn g(a: &str) -> bool { a == "${V}" }`);
    expect(after).toHaveLength(1);
    expect(after[0]).toMatch(/^5: literal/);
  });

  it("Rust: a lifetime is not a char literal (the lexer keeps going)", () => {
    expect(
      rsFindings(`fn f<'a>(x: &'a str) -> bool { x == "${V}" }`),
    ).toHaveLength(1);
    expect(
      rsFindings(
        `fn f() -> char { '"' } fn g(a: &str) -> bool { a == "${V}" }`,
      ),
    ).toHaveLength(1);
  });
});
