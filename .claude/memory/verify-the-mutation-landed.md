---
name: verify-the-mutation-landed
description: A mutation test must confirm the MUTATION actually changed executable code (and ONLY that line), not just that the test ran — misses so far: a whitespace-mismatched pattern, a doc comment quoting the predicate, and a whole-file substitution that also rewrote a source-text guard's own expected string. Anchor to one production line and diff before believing a pass.
metadata:
  type: project
---

This project repeatedly re-learns that a guard which merely *exists* is not proof (M10.9 WP3.5a:
three guards "looked like proof and were not"). **The mutation test written to check that has the
same failure one level up: a mutation that never lands makes a broken guard look fine.**

**Observed twice in one session (M11.5 WP3), both times reported as "the guard did not bite":**

1. `perl -0pi -e 's/=== ","/=== ";"/'` — the code reads `&& e.key === ","`; the pattern's spacing
   did not match, so **nothing changed**. Test passed. Looked like a guard hole.
2. `perl -0pi -e 's/e\.key === ","/e.key === ";"/'` — this hit the **doc comment on line 35**
   (*"Matches on `e.key === ","` …"*), which quotes the predicate verbatim, leaving the actual code
   on line 39 untouched. Test passed again.

Only after anchoring on the full statement did the mutation land — and the guard then failed
correctly on **2 of 7** assertions, including its own non-vacuousness meta-test.

**The rule: read the mutated line back before trusting the verdict.**

```bash
perl -pi -e 's/return e\.metaKey && !e\.shiftKey && e\.key === ","/…";"/' path/to/file.ts
sed -n '39p' path/to/file.ts   # ← the step that makes the result meaningful
./node_modules/.bin/vitest run path/to/guard.test.ts
```

**Two specific hazards worth internalizing:**
- **Doc comments that quote the code they document** are magnets for `perl`/`sed` patterns. Files in
  this repo are heavily commented and frequently restate expressions in backticks, so a naive
  pattern hits prose first. Anchor on a full statement (`return …;`) or target by line number.
- **A silent no-op reads exactly like "the guard has a hole."** The failure is
  indistinguishable from a real finding, and the wrong conclusion — "my guard is broken" — leads to
  weakening a guard that was fine.

**Corollary — isolate one variable.** A mutation that changes two things at once (e.g. reflowing a
line *and* altering a word) proves nothing about either. See
[[raw-guard-jsx-prose-needs-flattened-haystack]] for the same mistake made and corrected in the same
session.

Directly load-bearing for **M11.5 WP4**, whose entire deliverable *is* a mutation-proof (the
OFF-invariant guard's chord arm must be shown to FAIL on an ungated chord in `panelHost.ts`) — a
non-landing mutation there would report success while the hole stayed open.

**The other half: confirm the TEST RUN happened, too (paydown 2026-11-04 WP9, 2026-11-06).** A
mutation loop wrapped each run as `timeout 60 ./node_modules/.bin/vitest run … | grep -E "Tests |×"`.
**macOS has no `timeout`** (it is GNU coreutils), so every run failed with "command not found" before
vitest started, and the `grep` printed **nothing** for all five mutants. The mutants had landed
(each was `grep`-confirmed), but an empty verdict line reads as "no test failed", which is exactly the
false "guard hole" this memory warns about. It was caught only because a passing run should still print
a `Tests N passed` line. **Rule:** each mutant's output must contain a positive `Tests N …` summary
before its verdict means anything. Drop the wrapper (vitest has its own timeouts), or use a `perl alarm`
watchdog (see [[perl-alarm-watchdog-orphans-cargo-test-binary]] for its cargo caveat).

**The third trap: the mutant also rewrote the GUARD (M19 WP3, 2026-12-02).** This repo's caller guards
are source-text guards that quote the production line verbatim inside the test module (e.g. a dense
`"fnkill(&self)->…{self.run_teardown(&kill_steps(self.kill_timing))}"`). A whole-file
`perl -pi -e 's/kill_steps\(self\.kill_timing\)/kill_steps(DEFAULT_KILL_TIMING)/'` rewrote BOTH the code
and the guard's expected string, so the guard checked the mutant against itself and stayed green: a
false "guard hole". `grep -c` on the mutated pattern still said 1 (the guard line ends in `}"`, not
the anchor), so a landed-check alone did not catch it. **Rule:** anchor the substitution to the ONE
production line (`perl -pi -e '… if $. == N'`, or a `^(\s+)` prefix only production indentation
matches), then `diff <aside-copy> <file>` and require exactly one changed hunk at that line. A mutant
that does not compile is also invalid (a test run with no `test result` line proves nothing).


**The fourth trap: the subject test was already RED (M19 WP4, 2026-12-02).** A python string-replace
edit to `injectionFunnelGuard.test.ts` silently did nothing (`assert` fired, but the run continued):
Prettier had already re-wrapped the target text. The guard stayed failing, and the next two mutants
both reported a failing subject: "killed", meaninglessly. **Rule:** before planting any mutant, run the
subject test on the unmutated tree and require it GREEN (a `Tests N passed`, 0 failed); after a scripted
edit to the TEST file, re-read the edited lines (or re-run it) before trusting the baseline.

**The fifth case: did a FRONTEND mutant reach a bundled build? (M19 WP7, 2026-12-03).** For a `tauri build --debug`
bundle built from a swapped `src/` file, do not fingerprint the fix in the minified JS: a signature grep
(`instanceof Promise&&….catch`) gave 0 hits on the fix-absent bundle AND on HEAD, so it proved nothing. Use vite's
content hashes instead: the output name `dist/assets/main-<hash>.js` is deterministic. Record the mutant build's hash,
then run `./node_modules/.bin/vite build` twice on HEAD and require the same, DIFFERENT hash both times
(`_fbPc2C6` vs `BD_DEMHL`, `BD_DEMHL`). With only the one file swapped, the difference is the mutant.

