# Backlog

## SURFACE-2026-09-28-IS-TURN-START-FIRES-ON-MID-TURN-DEQUEUES
- **Source:** feature:build (`supervisor-activity-record`, P3.1 probe)
- **Target level:** product:arch
- **Type:** gap (upstream-blocked)
- **Summary:** `event_is_turn_start` (`status_broadcaster`) treats EVERY `UserPromptSubmit` as a turn
  start. CC fires `UserPromptSubmit` **at enqueue** for a prompt typed while a turn runs (M16.5 WP1),
  so the M13.5 turn prev/next markers are planted mid-turn. First seen in claudesk session `7a912f57`
  on 2026-09-15.
- **Context:** **Rewritten 2026-10-26 (M16.5 WP4). This was decided BY MEASUREMENT; do not re-derive.**
  Neither local discriminator is acceptable: CC fires no `Stop` on an Esc interrupt (0 of 16), so
  "no `Stop` since the last submit" (rule A) catches 30/34 queued prompts but drops the marker on 8/8
  first prompts after an Esc, and the safe variant (rule B) catches only 6/34. `event_is_turn_start`
  is therefore KEPT as is. Full record: `arch/status-channel-and-surfaces.md` §A.5 → "Queued prompts".
  Turn attribution (the `⚙`) is unaffected.
- **Suggested action:** Wait on the upstream ask, **anthropics/claude-code#105187** (filed
  2026-10-26 at the operator's instruction): a `queued` flag on `UserPromptSubmit`, or an interrupt
  hook. If either ships, capture a live payload (`[[cc-hook-capture-beats-docs]]`) and gate the
  marker on it. Until then there is nothing to build here.
- **Priority:** low
- **Status:** blocked on upstream (anthropics/claude-code#105187)

## SURFACE-2026-09-15-STAGING-AREA-FOR-PROMPT-INPUT

- **Priority:** medium
- **Surfaced by:** operator request (session, 2026-09-15)
- **Target:** product:roadmap
- **Type:** new-work
- **Status:** ⚠️ **PARTIALLY RESOLVED 2026-09-22 — REWRITTEN to the remaining open work.** F-a's
  four WPs all shipped (WP1 probe, WP2 store/ring/payload, WP3 the panel, WP4 send+stage). ⚠️ NOT
  deleted, because the operator's MOTIVATING CASE is still unverified — see below.

### What shipped (all three named failure modes addressed)

1. **"Messed up midway"** → an editable CM6 prose buffer with undo AND redo.
2. **"Deleted by accident"** → undo, plus a non-destructive per-project ring of the last ~10 sent
   drafts, recoverable from the panel (with a discard confirmation over a non-empty buffer).
3. **"Unintended shutdown"** → per-project `localStorage`, debounce-saved, reseeded on open;
   survives panel switch, workspace switch, reload and restart.

Sending works in both modes (⌘↵ submits, ⇧⌘↵ stages without submitting), through `injectCommand`
with `label: "staging"`. See CHANGELOG 2026-09-22.

### ⚠️ THE ONE THING STILL OPEN — and it is the reason the ask was made

**VOICE DICTATION IS ASSUMED WORKING, NOT VERIFIED.** The operator's words were *"when I input a
lot of stuff, sometimes it just got messed up midway"*, and the motivating case is **long
single-take voice dictation**. macOS text-input services **do not engage under `pnpm tauri:dev`
at all**, so neither agent nor operator can exercise dictation in a dev build — WP1's probe closed
ASSUMED-PASS with its question unanswered (task 1.4 never ran, and is deliberately left unticked).

⚠️ **The reopening condition is NARROW and OPERATOR-OWNED (ruling 2026-09-22):** raise this only
if the operator reports a dictation issue **after a release** that includes F-a. Do not re-probe,
do not re-raise at planning time, and do not treat the shipped mechanism as closing it.

**Delete this entry when** a released build has had dictation exercised into the Prompt panel and
the durability half holds — that is what the pain point was about, not the WBS being ticked.

## SURFACE-2026-09-12-ONE-TRANSITION-HAS-NO-PAUSE-POLICY-ROW-UPSTREAM

⚠️ **NARROWED 2026-09-12 at code-quality review — was "TWO TRANSITIONS".** `P13` (product-finalize → EXIT) is **terminal**, so no pause-policy row is owed and its absence was never a gap. The over-broad claim came from a gap classifier that keyed on an edge's *workflow* rather than its *target*; fixed, and the report now names exactly the dispatchable edge that is genuinely missing a row. **`I2` alone stands.**

- **Priority:** medium
- **Surfaced by:** M15 WP2 Phase 3 (feature:build) — the edge→policy-row derivation's coverage survey
- **Target level:** mccc (`transitions.md`) — a cross-repo question, NOT a Claudesk fix
- **Type:** gap

⚠️ **The survey found two transitions in `transitions.md` with no governing pause-policy row; only ONE (`I2`) is a gap** (see the NARROWED note above: `P13` is terminal). Found by exhaustively resolving all 111 edges against all 58 policy rows:

| Edge | From → To | Why it has no row | Dispatchable? |
|---|---|---|---|
| **`I2`** | `report → triage` | The incident table's `triage (I2→I3 / I2→I13)` row governs the exits **FROM** triage, not the entry **INTO** it | ⚠️ **YES** |
| **`P13`** | `product-finalize → EXIT` | The product table has a row for **P14** (the back-loop) but none for **P13** (the cycle exit) | no (terminal) |

**Why `I2` matters and `P13` does not (much):** `I2` is dispatchable, so a supervisor that defaulted "no row found" to AUTO would fire `/incident-triage` into a session with no policy sanctioning it. `P13` is terminal — nothing to fire — so its gap is a documentation inconsistency rather than a behavioral risk.

**How Claudesk handles them today (no patch applied):** `lookup.ts` returns an explicit `{outcome: "unmapped", reason: "no-row-upstream"}` — **never a default**, and the result union structurally has **no `cell` field** on that arm, so a caller cannot mistake it for a verdict. A standing test pins both ids, so a third gap appearing upstream fails loudly.

⚠️ **Deliberately NOT patched in Claudesk.** Inventing a policy row would be Claudesk deciding mccc's policy, crossing the ownership boundary settled 2026-08-14 (*Claudesk owns the drive mode's VALUE + TURN-BOUNDARY enforcement; mccc owns its MEANING*). The typed model records what upstream **says**, including where it says nothing. **The question belongs upstream:** should `I2` (report → triage) PAUSE like every other incident row, or AUTO?

⚠️ **Found by a TEST, not by the survey that preceded it.** The pre-implementation survey classified the unmapped edges but only eyeballed the **dispatchable** ones, so it reported one gap (`I2`) and missed `P13`. The exhaustive assertion caught the second. *A survey that filters before counting reports the filter, not the population.*

- **Status:** pending — upstream (mccc); consolidated into `HANDOFF-to-mccc-2026-09-23-paydown.md` (paydown-2026-09-23 WP2)

## SURFACE-2026-08-21-STATUS-PATH-KEYS-ON-CWD-ALONE-COLLAPSING-SESSIONS
- **Source:** feature:build (M13.5 WP2 Phase 1 — a rejected root-cause hypothesis that turned out to be a real, separate defect)
- **Target level:** product:arch (status-channel attribution model)
- **Type:** bug (live, low-frequency, cross-session status cross-talk)
- **Summary:** The status path resolves an event to a workspace by **`cwd` alone and never reads `session_id`**, so every CC session sharing a directory drives one workspace's dot. Verified: `session_id` occurs in `status_broadcaster/` only inside **test fixtures** (`mod.rs:338`, `:358`, `commands.rs:271-285`) — no production path reads it. In the captured instance at `status-channel.log.1:15948-15950`, **four** distinct sessions (`2c95b1a3`, `69a7ce96`, `76e288aa`, `23a9ad84`) drove `ws-3`, and the `UserPromptSubmit` that eventually cleared a blue dot belonged to a *different session* than the `Notification` that lit it.
- **Context:** ⚠️ **This was investigated as the cause of the stale-blue defect (`SURFACE-2026-08-06-AWAITING-INPUT-DOT-NEVER-CLEARS-FOR-A-BACKGROUND-AGENT` — since RESOLVED and deleted from this file; see CHANGELOG 2026-08-22) and REJECTED** — that defect was `agent_completed` falling through the notification-type fallback (fixed M13.5 WP2). Filed separately so the rejection is not mistaken for "not real": it **is** real, just not that. ⚠️ **Measured as rare: only 1 of 1,673** post-`Stop` notifications is cross-session, which is why it was deliberately NOT fixed inside a one-line classification fix. Affects any second CC session on the same repo — a bare terminal, a `bg` job, or two Claudesk workspaces on one project. ⚠️ Note it is *not* obviously a pure win to fix: per-session attribution needs a fold decision ("any session awaiting -> blue" keeps a stale blue if a session dies silently; "newest wins" can hide a genuine prompt) and a bound on the per-session map, since a session that dies without `SessionEnd` would leak an entry forever.
- **Suggested action:** Only if the frequency rises. If taken: attribute per `(cwd, session_id)`, fold explicitly (present both folds to the operator — this is a product decision, not a mechanical one), expire on `SessionEnd` (already registered; 51 events in the corpus), and bound the map for sessions that never emit one. ⚠️ Per `[[workspace-status-map-collapses-consecutive-events]]` this needs the **raw event stream**, not the status map. ⚠️ Also re-check `tray::aggregate_alarm` and PiP ordering — both fold the same broadcast, so changing one workspace's input set changes their shape.
- **The routine agent-run trigger is REMOVED (2026-11-06, paydown-2026-11-04 WP11).** On 2026-11-04 the re-raise trigger was met by our own convention: the agent's verify workspaces lived INSIDE the repo (`claudesk/tmp/scratch/*`), so every agent-driven CC session resolved to the operator's `claudesk` workspace (`resolve_cwd` takes the longest registered ancestor). That moved its dot, its blue overlay and its supervisor's turn ends. The supervisor risk was assessed LOW: a fire claims its turn once, and turn scoping stops at the last user prose line. WP11 moved them to `../claudesk-scratch/`, outside the repo. Verified in the installed app: scratch events now read `resolved=none`, while repo events still resolve to `ws-3`. **What remains is the original, rare case:** two REAL CC sessions on one repo (a bare terminal, a `bg` job, or two Claudesk workspaces on one project) still drive one dot.
- **Priority:** low (back from medium, 2026-11-06: the routine agent-run trigger is gone, so this is again "1 observed real instance in the corpus; no data impact — it degrades the ambient dot").
- **Status:** pending — was deferred to **F-b**, which shipped 2026-09-24 WITHOUT putting two workspaces on one tree ("the same directory under two profiles" is F-b Out of Scope; `WorkspaceRegistry` stays path-keyed and a row is one dir + one profile). So the trigger has not happened; still re-raise on the first real two-sessions-per-repo use. It travels with options (b)/(c) of the supervisor-hotfix "per turn" toggle-freshness finding, which is harmless for the same 1:1 reason (paydown-2026-09-23 fold-back).

## SURFACE-2026-08-18-GUARD-VOCABULARY-MISSES-RECYCLE-AND-SESSION
- **Source:** feature:build (M13 WP4 Phase 1 — individual guard-arm probes)
- **Target level:** product:arch
- **Type:** gap (guard predicate completeness, not a live defect)
- **Summary:** The OFF-invariant guard's shared `WORKFLOW_TERMS` list — `["workflow", "docs",
  "skill", "drivemode", "drive-mode"]` (`offInvariantGuard.test.ts:153`) — contains neither
  **"recycle"** nor **"session"**. Arms 1 (panel), 2 (menu id) and 3 (chord) all match through
  `namesWorkflowTerm`, so a `RECYCLE_SESSION` menu id, a `"recycle"` panel, or a `recycleChord`
  export would register **unseen** while the gate is OFF.
- **Context:** Found because an *invalid* probe presented **identically to a real hole**: adding
  `RECYCLE_SESSION: "workspace.recycleSession"` to `MENU_IDS` landed in executable code and left the
  guard 33/33 green. Re-probing with `WORKFLOW_DOCS` made arm 2 bite immediately, proving the arm's
  **assertion** is sound and its **vocabulary** is what is incomplete — the
  *guard-predicate-completeness* failure mode, distinct from a mutation that never lands.
  ⚠️ Live exposure today is **nil**: M13's Recycle affordance is a button guarded by its own
  predicate (`showRecycleButton`, arm 5x — mutation-proven this phase), and no menu id, panel, or
  chord names Recycle. The risk is entirely in the next surface: M15's supervisor is the likeliest
  author of a Recycle **menu item**, and it would land in exactly this blind spot.
- **Suggested action:** Decide deliberately rather than reflexively widening. Two shapes: (a) add
  "recycle"/"session" to `WORKFLOW_TERMS` — ⚠️ cheap but cross-arm, and "session" is a **common**
  word in this codebase (`ccSessionId`, `SessionRegistry`, `cc_session`), so it risks the
  cry-wolf false positives the term list's own doc comment warns get a guard deleted; or (b) follow
  WP2's precedent and assert **provenance by command prefix** for the new surface's own arm, leaving
  the shared list alone. ⚠️ WP2 deliberately declined to widen the shared list, so (b) is the
  standing precedent and (a) reverses it.
- **Priority:** medium (no live exposure; the arm's assertion is sound — the risk is the next
  surface, most likely M15's)
- **Status:** deferred — carry to next cycle (M13 close 2026-08-18); ⚠️ **M15 is the likely author of the first exposed surface** (a Recycle menu item) — decide (a) vs (b) *before* building it, not after. Standing precedent is (b). ⚠️ **Re-anchored 2026-09-23 (paydown fold-back):** M15 closed with a **headless** supervisor that owns NO guard arm, so it never authored the exposed surface. The anchor was then the supervisor activity surface, expected to own the **seventh** arm, but that surface **shipped 2026-09-28 WITHOUT a seventh arm**: all of it derives from `workspaceSupervisorReadout`, arm 6's existing subject (`arch/workflow-supervisor.md` §G). So this question still has **no concrete anchor**. Decide (a) vs (b) when a supervisor surface first needs its own arm.

## SURFACE-2026-07-31-EDITOR-MINIMAP-STALE-ON-FILE-UPDATE
- **Source:** operator report (2026-07-31, during the M11.5 bucket-scoping discussion)
- **Target level:** product:wbs (bug, small)
- **Type:** bug
- **⚠️ TITLE/SUMMARY CORRECTED 2026-08-01 (M11.5 WP2 Phase 1) — this is NOT a staleness bug.** Reproduced live; the real symptom is **the minimap stops painting partway down, leaving a blank tail**, while the editor still has content below. Nothing is stale. Operator: *"It was blank, not stale content."* The original framing below is retained for provenance and because it is what the first reproduction round tested (and disproved).
- **Summary (CORRECTED):** With **soft-wrap ON** and a document taller than one minimap canvas, the minimap paints only the first N lines and leaves the rest of the strip blank. **Root cause:** `@replit/codemirror-minimap`'s `canvasStartAndEndIndex()` derives `scrollPercent` from the editor's **wrap-aware** pixel scroll height but computes `totalHeight` from the **wrap-blind** source-line count (`LinesState.length × lineHeight`). With wrap on these diverge (measured: model believes 1167px, screen reality ~4545px), so the paint window barely advances, `endIndex` hits the document's last source line, the draw loop `break`s, and everything below goes unpainted. Clean A/B at 85% scroll on `CLAUDE.md`: **wrap ON → 3/34 canvas bands blank; wrap OFF → 0/34.** Upstream package limitation (it predates `lineWrapping`); Claudesk made it visible by shipping soft-wrap in M6 WP5. Our 68px `!important` clip is **not** implicated — it affects width, and every term in the fault is a height.
- **Summary (ORIGINAL, DISPROVED — kept for provenance):** The in-app editor's **minimap does not update when the file content changes.** The document text itself updates correctly — only the minimap render stays stale, so it stops corresponding to the buffer it is supposed to be an overview of. *(Disproved: 7 live recipes across both change sources — external disk reload and local typing, including line-count growth, hidden-tab remount, and split panes — all showed the minimap tracking the buffer correctly, with a calibrated canvas fingerprint that was proven to move on change and return exactly on undo.)*
- **✅ Prime suspect EXONERATED 2026-08-01 (settles the WBS's Finding 2).** `editorExtensions.ts:217`'s `showMinimap.compute([], …)` does freeze the facet *value*, but it is **not** the cause of anything reported here: in `@replit/codemirror-minimap@0.5.2` the `minimapClass` ViewPlugin re-renders on **every** update while the facet is merely non-null, and `TextState.shouldUpdate` fires on `docChanged` without ever consulting `showMinimap`. Confirmed empirically by the 7-recipe round-1 run. **Had this been "fixed" on the static inference alone, it would have shipped a no-op and closed a live bug** — Finding 2's reproduce-first insistence is what prevented that. *(Original suspect text: the empty deps array freezes the facet value including the `create`d container for the life of the `EditorView`.)*
- **Context:** The disk-change path that feeds the buffer is *not* suspected and appears sound — `EditorSplit.tsx` runs `checkDisk` → `diskDecision` (`diskConflict.ts`) → silent `reloadFromDisk` on a clean buffer / conflict popup on a dirty one, which is consistent with the operator's report that the text updates. So this is a minimap-extension problem, not a reload-plumbing problem. Worth checking **both** change sources at reproduce time, since they may not behave alike: (a) an **external** change reloaded from disk (CC editing the file — the common Claudesk case), and (b) **local typing** in the editor. If (b) is also stale, the minimap is simply not tracking the doc at all and the bug is larger than the reload path.
- **Not the M9 dashboard Minimap.** `src/components/workspace/dashboard/Minimap.tsx` is an unrelated component (time-analytics timeline). The editor minimap is a CM6 extension only — no dedicated component file. Don't cross-wire them when searching.
- **⚠️ ECOSYSTEM RESEARCH — nothing can be adopted (checked exhaustively 2026-08-01).** This is **upstream issue #1, "Bug: Support line wrapping", open since 2023-04-23 and filed by the maintainer himself**; his description independently confirms the diagnosis (*"Currently we assume lines do not wrap… We don't render the wrapped text/blocks on a new line"* — two sub-problems struck through as fixed, **the rendering one, ours, never was**). Repo is alive (pushed 2026-07-17, 70★), so this is an unfinished feature, not abandonware. Ruled out: `0.5.2` **is already latest**; standalone `codemirror-minimap@1.0.6` is **CM5-only** (`peer: codemirror >=5.15.0`, 2022); `@oeyoews/codemirror-minimap@0.5.3` is a stale republish that is *behind* upstream with **zero** wrap code; all **9 forks** are drive-by mirrors (the one commit-ahead is a perf change); and **none of the 14 all-time PRs** touches wrapping. There IS a maintainer WIP branch `line-wrapping` (sha `e5841a8`, 2023-06-22, 141+/60− over 2 files), **13 commits behind**, self-declared incomplete: *"Overscroll seems to be off · When out of viewport we can't measure posAtCoords, so we'll need some kind of estimation · Selection & Diagnostics don't work yet."*
- **⚠️ A FIX WAS ATTEMPTED AND FAILED — read this before trying again.** A `pnpm patch` port of the WIP branch's **geometry** half was built, measured live, and **reverted to pristine** (2026-08-01). The three changes: `totalHeight ← view.contentHeight / SizeRatio`; `startIndex` via `lineBlockAtHeight()`; flat per-line budget replaced by real `lineBlockAt().height` advances with height-based loop termination. **Result: the minimap rendered essentially blank at every scroll position — worse than the bug.** Instrumenting the live loop showed **the geometry is correct** (`startIndex 198` in range; 18 lines correctly filling the 1085px canvas); the failure is downstream: `drawLine()` paints each source line as **one ~4px row** while the cursor advances by the line's true wrapped height (measured advances of 178.7 / 168.8 / **217.5**px for single lines), leaving thin slivers of text separated by large gaps. **The geometry port is necessary but NOT sufficient.**
- **Suggested action:** **A complete fix requires rewriting `text.ts`'s `drawLine` to emit each line's wrapped *segments* across multiple rows, in addition to the geometry port.** That is exactly what upstream left undone (*"This is pretty close, now we need to wrap the actual elements"*) and why it has sat for three years — it is a rewrite of the line-drawing path with an unsolved off-viewport measurement problem, **not** a geometry tweak. Size it as its own feature, not a papercut. Two cheaper alternatives were **explicitly rejected by the operator** and should not be re-proposed without new information: *clamping* the scroll model (would paint the full strip at a **wrong scale**, trading an obvious defect for a misleading one) and *disabling the minimap when wrap is ON* (guts the feature precisely on the long prose files where it earns its keep). If revived, the geometry half is recoverable from the WP2 record — the diagnosis, the A/B, and the live instrumentation are all preserved in `workflow-system/state/archive/editor-minimap-stale-on-file-update.md`. Also still binding: any fix that recreates the container MUST preserve the `cm-minimap-narrow` marker class or the 68px width clip in `App.css:2129` silently regresses.
- **Priority:** medium (the minimap is a navigation aid that is actively misleading while blank — worse than absent; but the editor is fully usable, the text is always correct, and turning soft-wrap OFF is a complete workaround)
- **Status:** **DEFERRED to backlog 2026-08-01 (operator decision) — REMOVED from Milestone 11.5.** Was M11.5 WP2; re-scoped out after the attempt above proved it is feature-sized rather than papercut-sized, and the bucket's stated value is that it stays tight. **M11.5 continues at WP3.** Revive as its own feature item when the `drawLine` rewrite is worth funding.

## SURFACE-2026-09-18-DOC-COUNT-NEEDS-A-GENERATOR-NOT-A-DETECTOR
- **Source:** feature:verify-codify (M14 WP4 Phase 4)
- **Target level:** product:arch
- **Type:** new-work
- **Summary:** The OFF-invariant guard's shape (6 arms / 9 subjects) is restated as prose in ~8 live places with no mechanical link to the code, and it has drifted repeatedly. A **detector** guard was built and mutation-tested at M14 WP4 and **does not work** — it caught 1 of 4 mutants, missing both real-world defect shapes. The viable mechanism is a **generator**, not a detector.
- **Context:** ⚠️ **Measured, not speculated.** The detector needs to separate "this doc ASSERTS the count is N" from "this doc RECORDS that the count WAS N", and the docs deliberately contain both — often adjacent, because every correction leaves a retraction note beside the corrected claim (`source-text-guards.md` entry 14). Its exempt list needs a milestone-reference token to skip historical records; that token exempts **21 of 117** candidate lines (**17%**), including the line carrying a live stale claim. Narrowing it re-admits the historical records that must not be flagged. The discriminator is authorial intent, which a source-text predicate cannot express (`extract-for-import-when-a-raw-guard-cant-express-the-property`). The full mutation table and root-cause analysis are in the WP4 WIP's `## Codify Decision — Phase 4`.
- **Suggested action:** If this drifts again, invert the mechanism: make the count a **generated artifact** rather than something to detect. Options: (a) a single source-of-truth line emitted by a script that docs `include`, (b) an HTML-comment marker (`<!-- guard-count -->…<!-- /guard-count -->`) whose content a test REGENERATES from `armSubjects` and fails on diff — a generator's output is unambiguous where prose intent is not. ⚠️ **Do not re-attempt the detector shape** without reading why it failed first.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M16 close, 2026-10-20)*

## SURFACE-2026-11-04-REOPENED-WORKSPACE-CC-PANE-NEVER-PAINTS
- **Source:** inbox live check (drive-mode picker, `/session-start` half, 2026-11-04), dev build
- **Target level:** task
- **Type:** bug (suspected; seen ONCE, NOT reproduced on a deliberate probe)
- **Summary:** After a workspace was closed and the same project reopened in the same app instance, the new CC pane once stayed blank for minutes while CC was alive and working: hooks arrived, the status went Running → Awaiting input, and the transcript held a full turn plus a pending `AskUserQuestion`. Nothing painted, and a window `resize` did not repaint it. The original instance was 2026-11-04 on `restore-test`: Close Anyway, picker-row drive mode → None, reopen (`cc-2`, no `--continue`).
- **Probe 2026-11-06 (paydown-2026-11-04 WP11) — NOT reproduced.** Run on a FRESH `pnpm tauri:dev` (no HMR history, no source edits mid-run), on the moved `claudesk-scratch/scratch-c`. Instrument: screenshots scored for CC-pane text pixels and eyeballed; a blank pane reads 0.0000. All three arms painted:
  - (A) first open: 0.0016, CC's trust dialog;
  - (B) normal close, then reopen: 0.0012 at 15 s;
  - (C) the reported sequence: a turn in flight (`background_work`) → close → guard → **Close Anyway** → picker-row drive mode autopilot → **None** → reopen by row click, spawned without `--continue` like the original `cc-2`: 0.0012 at 15 s, 0.0011 at ~33 s and ~80 s.

  Probe matrix: archived WIP `paydown-2026-11-04-wp11-scratch-out-of-repo-and-pane-probe.md` → "T7 probe".
- **Still unexplained.** The 11-04 run's app had a long agent-driven history in that instance, which this fresh launch did not; `[[hmr-stale-across-file-rename]]` is the known way a long-lived dev window fakes a defect. The leads, uninvestigated:
  - the PTY early-output buffer never released, because the reopened pane's `cc_ready` / listener attach targeted the old session;
  - a stale per-workspace listener after the forced close.
- **Suggested action: an installed-build WATCH, not active work.** If a reopened pane is ever seen blank in the INSTALLED app, capture the following before touching anything, then trace `cc_ready` and the output listener for that session id:
  - the session id;
  - whether the status dot is moving;
  - `ps` for the `claude` child;
  - a screenshot at about 30 s and about 2 min.
- **Priority:** low (one dev-build sighting, and one clean deliberate probe; raise to medium on any installed-build sighting, since a blank pane hides an awaiting question)
- **Status:** open — watch

## SURFACE-2026-11-09-F10B-MEASUREMENT-COUNTS-A-CORRECT-FSD-CHAIN-AS-A-STOP
- **Source:** task:act (backlog-paydown-2026-11-08 WP1, the F10b re-measure)
- **Target level:** upstream (mccc) — `tools/analysis/measure-f10b-handback-rate.py`
- **Type:** bug (measurement instrument)
- **Summary:** The script's classifier `vh()` counts an F10b turn as chained only if the next assistant turn invokes `feature-verify-human`. But in **FSD**, F10b correctly SKIPS verify-human and chains into `feature-verify-codify`, and the drive-mode gate (`AUTO` regex) admits FSD turns. So **every FSD F10b turn reads as a stop.** All 8 post-fix "stops" were this: 3 in the 2026-11-04 reading (`--since 2026-09-22`, read as a 1.5% residual) and 5 more in `--since 2026-11-04` (read as 8.1%). Each was checked by hand and each chained into `feature-verify-codify`. The corrected post-fix rate is **0 of 257**.
- **Context:** A reading of 8.1% would have triggered the "rate climbing back toward 7% reopens the upstream ask" branch of the close rule on a pure instrument artifact. ⚠️ The pre-fix baselines in `tests/results/M-PROSE-SHIP-BASELINE.md` may carry the same inflation, wherever FSD sessions fall inside their windows.
- **Suggested action:** In FSD context, count a `feature-verify-codify` invocation as the chain, or more generally accept the mode's next skill. Add a fixture with one FSD F10b → codify turn that must read as chained. Then re-derive the pre-fix baselines to see whether any moved.
- **Priority:** low (the F10b entry it was measuring is resolved; this matters only for future readings)
- **Status:** open — upstream (mccc); **sent 2026-11-27** (`HANDOFF-to-mccc-2026-11-27-f10b-classifier-and-install-sh-backup.md`, §1; re-checked present at mccc `f8e8873`). Stays open until mccc applies or declines it.

## SURFACE-2026-11-27-APPBOOT-PIP-MOUNT-TEST-FLAKY-UNDER-GATE-LOAD
- **Source:** feature:verify-auto (paydown-2026-11-27 WP10 Phase 2, full `pnpm verify:auto`)
- **Target level:** task
- **Type:** tech-debt (flaky test)
- **Summary:** `src/__tests__/appBoot.test.tsx` › "src/pip/main.tsx mounts the PiP surface" failed once in a full gate: `expected [ 'profiles_list', …(16) ] to include 'pip_get_layout'`, with 8 unhandled `window.__TAURI_INTERNALS__.transformCallback is not a function` errors from `useTauriListen` → `listen`. WP10 changed no frontend file. The test passed 3/3 run alone, and the full `vitest run` re-run passed 4225/4225.
- **Context:** The unhandled `transformCallback` errors suggest a listener effect from one boot case (or a StrictMode re-mount) running after that case's `mockIPC` teardown or before the next case's setup, so the PiP case reads an IPC log missing its `pip_get_layout`. Like the `hook_socket` flake, a red gate on a timing race trains re-runs.
- **Suggested action:** Reproduce under load (e.g. `vitest run` with the whole suite, or `--pool=forks --poolOptions.forks.singleFork`); check that each boot case awaits its mount and unmounts before `clearMocks()`, and that the `pip_get_layout` assertion waits for the call instead of reading the log once. Mutation-prove the fixed test still fails when the PiP entry skips `pip_get_layout`.
- **Recurrence (2026-12-02, M19 WP6 Phase 3 verify-auto):** the same signature again (`expected [ 'agent_availability', …(18) ] to include 'pip_get_layout'` + 8 unhandled `transformCallback is not a function`), in a 34 s full gate with no frontend file changed (a Rust-only phase). 5/5 green alone. Second sighting in a week, so it now recurs at roughly one gate in ~15.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*

## SURFACE-2026-11-20-INSTALL-SH-RERUN-DELETES-AN-EXISTING-CLAUDE-MD-BAK
- **Source:** feature:build (M18 WP3 probe, P1.3, after verify-self caught the first record's gap)
- **Target level:** upstream (mccc `install.sh`), with a note for M18 WP7 (Update)
- **Type:** bug (upstream hygiene)
- **Summary:** A re-run of `install.sh` on an account that already has the workflow block is **content**-idempotent but not metadata-idempotent, and it deletes an existing `~/.claude/CLAUDE.md.bak`. On the "block present" path it does `cp CLAUDE.md CLAUDE.md.bak` (overwriting whatever `.bak` was there), `mv $(mktemp) CLAUDE.md` (new inode and mtime, mode **0600**), then `rm CLAUDE.md.bak` when nothing changed. Measured in a sandbox root on the mini, 2026-11-20: a planted `.bak` holding other content was gone after one re-run, and `CLAUDE.md` went from 0644 to 0600 with the same sha.
- **Context:** M18 WP7's Update runs `install.sh` again on a Managed install, so every Update carries this. The 0600 mode is harmless for the owning user. The lost `.bak` is the real cost: a user's own backup under that name, or the backup from an earlier `[update]` run, is destroyed silently. Not a Claudesk bug; Claudesk only runs the script (the scripts are the source of truth, `arch/claude-substrate.md` §R.3).
- **Suggested action:** upstream (mccc): write the backup to a fresh name (`CLAUDE.md.bak.<timestamp>`), or only `cp` to `.bak` when the result differs, and keep the original file's mode (`cat "$updated_tmp" > "$GLOBAL_CLAUDE_MD"` instead of `mv`). Send it in the next mccc handoff. Claudesk side: no change; WP7's Update stays as designed (the probe found no duplicate block and no prompt).
- **Priority:** low
- **Status:** open — upstream (mccc); **sent 2026-11-27** (`HANDOFF-to-mccc-2026-11-27-f10b-classifier-and-install-sh-backup.md`, §2; re-checked present at mccc `f8e8873`). Claudesk only re-runs the script. Stays open until mccc applies or declines it.

## Code-quality findings — paydown-2026-11-27-wp5-input-and-listeners (2026-11-27)

- **Pointer:** **2 MAJOR + 5 MINOR** from the review of `bc161e8`. MAJOR: the `restoreFocus` fallback selects the CC pane by a test hook + xterm class, and both its tests hand-build that DOM; the StrictMode test fakes a sync throw, so the async-rejection branch that fixes the live symptom is unpinned. MINOR: a redundant `workflowFeaturesEnabled` + stale comment; the host-store retry needs a later subscriber; the listener-count regex misses inferred calls; two over-wide doc lines; uneven "origin" wording. Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# paydown-2026-11-27-wp5-input-and-listeners — 2026-11-27`.
- **Priority:** medium (the 2 MAJORs), low (the rest)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** one small test-precision follow-up task; the two MAJORs are both "test against the real shape" fixes.

## Code-quality findings — hook-listener-read-timeout (2026-11-27)

- **Pointer:** **1 MAJOR + 5 MINOR** from the review of `e96e3b4`. MAJOR: the 2 s timeout caps one stall, but a byte-every-2-s client holds the loop and stalls add up on a bad shared `ssh -R` link (the backlog can fill again); why the forwarded channel never closed is still unknown. MINOR: a per-connection `try_clone` the doc says is free; the EINVAL check's call site is unpinned; a third `now_ms`; a stale writer list in the `status_log` doc; `lines=` counts garbage lines. Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# hook-listener-read-timeout — 2026-11-27`.
- **Priority:** medium (the MAJOR), low (the rest)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** the MAJOR waits for the next stall's `HOOKSOCK` line (evidence first); the MINORs fit one small cleanup task.

## Code-quality findings — paydown-2026-11-27-wp6-rust-small-correctness (2026-11-27)

- **Pointer:** **3 MINOR** open from the review of `7f14181` (its MAJOR, the §H doc drift, was resolved at the feature's finalize): the `remote_fs` const assertion is weaker than its comment; `CheckResult.name`'s doc omits the zsh-127 → `tools` exception; an article + over-long doc lines left by the rename. Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# paydown-2026-11-27-wp6-rust-small-correctness — 2026-11-27`.
- **Priority:** low (all)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** one small comments-only task.

## Code-quality findings — paydown-2026-11-27-wp8-workspace-notices (2026-11-27)

- **Pointer:** **7 MINOR** from the review of `53bac5a`: the toast stack's empty area blocks clicks to the pane (CSS `pointer-events`); OSC 52's failure sink is optional; `osc52Text` is a test-only wrapper; `OpenTimeNotice` duplicates the toast types; `FireRun.inject` was widened to `unknown`; `project_label` derives the project name separately from the picker's `display_name`; the close-not-ended mirror's new TS checks match the whole file. Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# paydown-2026-11-27-wp8-workspace-notices — 2026-11-27`.
- **Priority:** low (all)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** one small task. The CSS click-through fix is the only one a person would notice; the rest are typing, duplication and guard precision.

## Code-quality findings — paydown-2026-11-27-wp9-cc-session-shape (2026-11-27)

- **Pointer:** **5 MINOR** from the review of `ee37ae3`: a third `DriveMode` → wire-string conversion (with failure handling that differs from the other two); the env's drive-mode lookup is written twice; `SessionRegistry::spawn` has four parallel `match &target` blocks; some re-spelled guards' failure messages dump the whole body; arch §C's `SpawnTarget` parent line is stale. Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# paydown-2026-11-27-wp9-cc-session-shape — 2026-11-27`.
- **Priority:** low (all)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** one small task. The arch line is a doc fix; the other four are duplication and guard precision inside `cc_session`, best taken together (two of them re-spell the same caller guards).

## Code-quality findings — paydown-2026-11-27-wp10-remote-link-lifecycle (2026-11-27)

- **Pointer:** **6 MINOR** from the review of `226f863` (0 CRITICAL, 0 MAJOR): the status-funnel guard's blind spots (`emit_to`/`emit_filter`/UFCS, a textual "inside a settle" check); the undocumented post-reap window before `forget_master`; the `orphaned_masters` doc's "directly under" claim; a second `try_state` in `drain_loop`; `apply_link_edge` ignoring a failed emit; a test placed above the `use` lines.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# paydown-2026-11-27-wp10-remote-link-lifecycle — 2026-11-27`.
- **Priority:** low (all)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** one cleanup task (the guard forms + the two doc fixes + the drain-loop handle).

## Code-quality findings — m19-wp3-agy-session (2026-12-02)

- **Pointer:** **1 MAJOR + 2 MINOR** open from the review of `92aea81` (0 CRITICAL; a 5th MINOR was fixed before WP3's finalize, and 2 MINOR were resolved by M19 WP4: `from_stored` dead error paths, the arch `ResumeFlag`/rename drift). MAJOR: the "conversation-id agent needs an exact key" continue rule is duplicated between `resolve_agent_resume` (spawn) and `announce_actions_with`, with two home sources and no test tying label to click. MINOR: `spawn` re-resolves home/data dir; `runtimes.md` per-run bullets.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m19-wp3-agy-session — 2026-12-02`.
- **Priority:** medium (the MAJOR); low (the 2 MINOR)
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*
- **Pickup shape:** one small refactor: a shared `continue_arm_available` predicate in `cc_session` with one home source (fold in `SURFACE-2026-12-02-ANNOUNCE-NO-STAT-PROPERTY-UNTESTED`), then the runtimes collapse.

## SURFACE-2026-12-19-PROMPT-FOCUS-CHORD-LIVE-TEST-COLD-CACHE-FLAKE
- **Source:** feature:build (m21-wp3-phone-sheet Phase 3)
- **Target level:** product:wbs
- **Type:** tech-debt (flaky test)
- **Summary:** `promptFocusChordLive.test.tsx` › "when the Prompt panel is ALREADY front (remote…)" failed twice in a row (once in a `vitest run src/components/workspace src/__tests__` batch, once alone), then passed 11/11; the failure was "focus is in the Prompt editor (got xterm-helper-textarea)".
- **Context:** Both failures were the first runs after new modules appeared (a cold vite transform cache); the test mounts only RightPanelHost + PromptPanel (not `Workspace`, so not the change being built) and waits a fixed `settle(30)` for CM6 focus. A red gate on a timing race trains re-runs.
- **Suggested action:** Replace the fixed settle before `expectPromptFocusedAtEnd` with a bounded wait-for (poll ≤1 s for the Prompt editor to hold focus); reproduce by clearing vite's cache (`node_modules/.vite`) before a run.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*

## SURFACE-2026-11-27-UNIDENTIFIED-RUST-LIB-TEST-FLAKE
- **Source:** task:verify (hook-socket-closed-peer-test-flaky)
- **Target level:** task
- **Type:** tech-debt (flaky test)
- **Summary:** During 40 full runs of the Rust lib test binary (`target/debug/deps/claudesk_lib-*`, all tests, sequential), one test OTHER than the hook_socket closed-peer test failed once (run batch 1, 1/20; 0/20 in batch 2). Its name was not captured: the counting loop tallied failures without printing them.
- **Context:** The closed-peer flake is now fixed, so any remaining red in `pnpm verify:auto`'s `cargo test` step is this one (or the `appBoot` PiP vitest flake). The next red gate should record the failing test's name before re-running.
- **Suggested action:** Next time a `cargo test` step goes red, capture the `^test .* FAILED` line and the panic. Or loop the lib binary ~50× printing only failing test names, then de-flake whatever turns up.
- **Sighting 2026-12-19 (m21-wp3 Phase 3 codify, full gate):** a red `cargo test` step, now NAMED: `tests/agy_hook_pl_output.rs` › `every_fixture_payload_forwards_the_section_c_shape_and_nothing_private`, panic at line 239 `SessionStart: exit ExitStatus(unix_wait_status(14))` (wait status 14 = SIGALRM: the agy hook script hit its own alarm while the machine was loaded by the parallel test run); it passed on both re-runs. Not a lib test (an integration binary), so the title's "lib" may be wrong; check whether earlier unnamed reds were this one. Suggested: give that fixture run a longer alarm, or run the script with a test-only timeout env.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*

## Code-quality findings — m19-wp4-agy-surfaces-picker (2026-12-02)

- **Pointer:** **2 MAJOR + 5 MINOR** from the review of `df43da8` (0 CRITICAL). MAJOR: an agent switch drops a `restore` announcement too (only `continue` is retired backend-side), so Claude → agy → Claude in one picker mount skips the next `/session-restore`; and comments still state the reversed unknown-agent refusal (incl. a now-false `apply_project_agent` doc). MINOR: lossy caps→surfaces mapping named after one agent; the `"core"` guard excludes `autoResumeFire.ts`; a contradictory transcript-gate comment; switch losses computed twice; `RightPanelHost` passes `undefined` while holding the agent.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m19-wp4-agy-surfaces-picker — 2026-12-02`.
- **Priority:** medium (the 2 MAJOR: the restore drop is a behaviour bug); low (the 5 MINOR)
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*
- **Pickup shape:** one small paydown task: narrow `withoutAnnouncement` to `continue` (+ a live picker test), sweep the unknown-agent prose, then the MINOR polish.

## SURFACE-2026-12-02-ANNOUNCE-NO-STAT-PROPERTY-UNTESTED
- **Source:** feature:verify-self (M19 WP3 Phase 3)
- **Target level:** product:wbs
- **Type:** tech-debt (test gap)
- **Summary:** No test holds the property "an OFF gate, or a row without the `session_restore_signal` cap (an `agy` row), does no `.session.md` stat in `announce::announce_actions_with`". The guard `the_gate_guards_every_session_md_stat` only checks that every `has_session_md(` call sits behind `arm_available(`, not what that call is given: a mutant `arm_available(ACTION_RESTORE, project_gate || true) && has_session_md(…)` kept all 37 `announce::` tests green (the announced result is unchanged, only the IO).
- **Context:** The property is true in the code today (the cap is folded into `project_gate`, which short-circuits the stat). It matters because the M12 design promises an OFF gate does no project-dir IO, and WP3 extends the same promise to `agy` rows.
- **Suggested action:** Inject the stat (`has_session_md` as a `&dyn Fn(&Path) -> bool`, like `has_conversation`) into `announce_actions_with`, and assert it is never called for an OFF-gate row and for an `agy` row; mutation-prove both.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*

## SURFACE-2026-12-02-PROFILE-SWITCH-LEAVES-STALE-ANNOUNCEMENT
- **Source:** feature:build (M19 WP4 Phase 2 back-loop)
- **Target level:** product:wbs
- **Type:** bug (cosmetic)
- **Summary:** Changing a row's PROFILE in the picker leaves its `↻ continue` announcement on screen, though `set_project_profile` cleared the row's unclean-exit flag backend-side. The announce map is read once at picker mount.
- **Context:** The agent switch had the same defect and the operator ruled "after switching, the ↻ continue state should just be reset and gone" (M19 WP4 Phase 2 verify-human); that fix (`withoutAnnouncement` in `handleAgentCommitted`) was not extended to the profile handler because it was not asked for. Harmless (the click re-derives and resumes nothing) but the label is untrue.
- **Suggested action:** call `setAnnounceMap((m) => withoutAnnouncement(m, projectPath))` in `ProjectPicker`'s `handleProfileCommitted` too, with a live test like `pickerAgentLineLive`'s.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*


## Code-quality findings — m19-wp5-agy-status-backend (2026-12-02)

- **Pointer:** **1 MAJOR + 3 MINOR** open from the review of `8ab2cb9` (0 CRITICAL; 2 MINOR resolved at M19 WP6: the fixture copy and the `REGISTRY` agent). MAJOR: the "unknown agent tag is dropped" rule is re-enforced at four `HookEvent` consumers instead of being parsed once at the wire boundary, so a fifth consumer could forget it. MINOR: 84 test call sites spell `crate::agent::Agent::Claude` (churn); `is_none_or` needs Rust ≥1.82 (CLAUDE.md says ≥1.77); two arch lines keep a superseded design sentence.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m19-wp5-agy-status-backend — 2026-12-02`.
- **Priority:** medium (the MAJOR); low (the 3 MINOR)
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*
- **Pickup shape:** the MAJOR fits a small paydown task (typed agent tag at `HookEvent` parse, the four consumers switched to it, existing tests as the net); the rest are one-line polish.

## SURFACE-2026-12-02-AGY-HOOK-COSMETIC-GUARD-GAPS
- **Source:** feature:verify-self (M19 WP6 Phase 2, re-verify #4)
- **Target level:** product:arch
- **Type:** gap (test fidelity)
- **Summary:** Three edits to `resources/claudesk-agy-hook.pl` that keep `tests/agy_hook_pl_output.rs` green without breaking R-9 or a stated outcome: (1) a compile-time `use JSON::PP;` above `use strict;` (loads modules before the alarm, contradicting header point 3); (2) dropping `$sock_path eq '' ||` makes a both-empty run write a trace into the CWD; (3) a forked socket writer that outlives the parent holds stderr past the bound (whether `agy` waits on the hook's stderr/process group is unprobed). (A fourth, trace privacy, was resolved in the same WP's Phase 2 verify-codify.)
- **Context:** The R-9 bound and the §C line are pinned behaviorally; these are second-order.
- **Suggested action:** optionally assert no file appears in the CWD on the both-empty run; the other two only if `agy`'s process-group behavior is ever probed.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*

## SURFACE-2026-12-02-HOOK-INSTALL-REPLACES-A-SYMLINKED-HOOKS-FILE
- **Source:** feature:verify-self (M19 WP6 Phase 3, runner probe)
- **Target level:** product:arch
- **Type:** gap
- **Summary:** Both hooks-file writers (`hook_install::named_entry::write_root` for `~/.gemini/config/hooks.json`, and the original `hook_install::write_settings` for `~/.claude/settings.json`) write by tmp + rename. When the file is a SYMLINK (a dotfiles-managed config), the rename replaces the link with a regular file: the user's entries are carried over (no data loss), but the link to the dotfiles repo is silently cut, and the dotfiles copy no longer gets Claudesk's entry.
- **Context:** Shown live in a scratch run (link → regular file; target unchanged). The operator's own files are not symlinks today, so nothing is affected now; this matters for a dotfiles user of the open-source app. The shipped CC writer has behaved this way since M3.
- **Suggested action:** resolve the path with `canonicalize` before the write (write the temp beside the TARGET and rename over the target), for both writers; a test with a symlinked file asserting it is still a symlink and the target holds the entry.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*

## SURFACE-2026-12-03-TIME-NATIVE-ROWS-RECORDED-FOR-AN-AGY-WORKSPACE
- **Source:** feature:build (M19 WP6 Phase 4, P4.2 live run)
- **Target level:** product:arch
- **Type:** gap
- **Summary:** With time tracking on, typing into an `agy` workspace writes `claudesk-native` `KeystrokeActivity` rows (and an `ActiveSurface` row) keyed by the workspace's PTY session id (`cc-1`), with `workspace_id` and the scratch `cwd` in `meta`. The R-6 exclusion (`time_store::write_gated` refuses a hook line whose agent lacks `time_analytics`) covers only the HOOK path; the native input tap never asks the caps.
- **Context:** Seen live 2026-12-03 (12 + 1 rows during a short `agy` session; 0 hook rows, so the WP5 exclusion itself holds). Arch §F says `agy` turns are never recorded as CC sessions; a native row is human input, not an `agy` turn, so whether it should count (time spent in Claudesk, any agent) or be dropped (the cap says no time analytics for that agent) is a product decision. A report that groups native rows by session id may show an `agy` workspace as an unpaired CC-like session.
- **Suggested action:** decide; if dropped, gate the native writers (`time_set_active_context` / the keystroke path) on the active workspace's agent through `agent_caps(..).time_analytics`, with a test on the write gate and a positive control for a CC workspace.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)*

## Code-quality findings — m19-wp6-agy-hooks-install (2026-12-03)

- **Pointer:** **1 MAJOR + 4 MINOR** from the review of `c36f54a` (0 CRITICAL). MAJOR: `hook-install-error` has no frontend subscriber, so an install failure (e.g. a malformed user-owned `~/.gemini/config/hooks.json`) is invisible in an installed build (the M3 CC path shares the orphan emit). MINOR: the hook script's header names a ghost module (`hook_install::agy`); `NamedRoot::merge` checks only the first duplicate of our key; the read-modify-write race between dev and prod is undocumented (and a rewrite resets the file mode); two socket-capture test harnesses for the same script.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m19-wp6-agy-hooks-install — 2026-12-03`.
- **Priority:** medium (the MAJOR); low (the 4 MINOR)
- **Status:** deferred — carry to next cycle *(M19 close, 2026-12-03)* — incl. SURFACE-2026-12-03-QUALITY-HOOK-INSTALL-ERROR-HAS-NO-SUBSCRIBER: operator ruling at the M19 close (2026-12-03): **leave backlogged** (not fixed before M20)
- **Pickup shape:** the MAJOR is a small task (a buffered install-error state + a toast, or a status-log line plus a doc fix), and covers the CC path too; the MINORs are one-line doc or test polish.

## Code-quality findings — m20-wp2-new-project-sheet (2026-12-04)

- **Pointer:** **5 MINOR** open from the review of `50fd93f` (0 CRITICAL, 0 MAJOR; a 6th, the M19 arch lines reading "11 subjects" as current, was fixed at the M20 close): Open Folder… routes on a pre-load empty `recents` (a listed folder picked in the first round trip shows the sheet and its choices are silently ignored); `agentTierGuard` re-pins the OFF-guard's subject total; the Open Folder… source guards are keyed on the local name `picked`; the sheet claims `aria-modal` without a focus trap (shared with `ConfirmModal`); drive-mode/profile `<select>` options copied across 3/2 surfaces.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m20-wp2-new-project-sheet — 2026-12-04`.
- **Priority:** low (all)
- **Status:** deferred — carry to next cycle *(M20 close, 2026-12-04)*
- **Pickup shape:** each is a small, independent edit; the guard re-pin is a one-liner; the focus trap wants a live check (jsdom ignores `inert`).

## SURFACE-2026-12-15-XTERMPANE-SPREAD-DEPS-LINT-WARNING
- **Source:** task:act (pip-status-snapshot-on-mount)
- **Target level:** task
- **Type:** tech-debt
- **Summary:** `pnpm lint` prints one warning on every run: `XtermPane.tsx` spawn effect, "React Hook useEffect has a spread element in its dependency array" (`react-hooks/exhaustive-deps`). The `eslint-disable-next-line` sits on the `}, [` line, but the rule reports on the `...spawnTriggerDeps(...)` line below it, so the disable covers nothing.
- **Context:** Present since `92aea81` (M19 WP3, 2026-12-02). Not fatal (`eslint .` has no `--max-warnings 0`), but a standing warning trains readers to skip lint output, and the comment claims a suppression that is not in effect.
- **Suggested action:** Move the disable to the line the rule reports on (or use a block `eslint-disable`/`enable` pair around the dep array), then confirm `pnpm lint` prints 0 problems. Consider `--max-warnings 0` on `lint` so a new warning fails the gate.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*

## SURFACE-2026-12-18-PIP-STUCK-ON-ONE-DESKTOP
- **Source:** operator report (2026-12-18, during M21 WP1); fixed in code by task `pip-stuck-on-one-desktop` (2026-12-18), archived in `workflow-system/state/archive/`.
- **Target level:** task (verification only)
- **Type:** bug
- **Summary:** Remaining open work: confirm the fix in an INSTALLED build. The code fix (re-join a shown PiP stranded on another desktop, on every desktop switch) is dev-verified live and shipped in `v0.12.0`, installed on this Mac (seen 2026-12-23).
- **Context:** The macOS-side trigger that drops the panel to one Space was never reproduced; the fix heals it at the next desktop switch whatever the cause. Installed-build stderr is not visible, so the `re-joined all Spaces` log line cannot be the evidence there.
- **Suggested action:** On the installed `v0.12.0`: with PiP mode On and a workspace open, switch desktops several times over a working day, then read the installed PiP's Space membership with SkyLight `SLSCopySpacesForWindows` (the task's `spaces.swift` recipe is in the archived WIP): all 4 user Spaces = PASS. A positive observable, not "no complaints".
- **Priority:** medium
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*: runnable now, waiting on ordinary use with PiP on. Readings on the installed `v0.12.1` (up since 2026-12-24 10:51): ~12:06 (desktop 1 active) and 12:08 (desktop 4 active), both all 4 user Spaces. Too early for the working-day criterion; one more reading at least several hours later closes this

## SURFACE-2026-12-19-CC-ALTERNATE-SCREEN-VS-XTERM-VIEWPORT-FEATURES
- **Source:** feature:verify-self (m21-wp4-input-commands Phase 2)
- **Target level:** product:arch
- **Type:** gap
- **Summary:** Claude Code (v2.1.353, seen live 2026-12-19) draws in xterm's ALTERNATE screen with SGR mouse tracking (`mouseTrackingMode: any`): `buffer.active.type === "alternate"`, `baseY` 0, no scrollback. Anything in Claudesk that moves or reads xterm's viewport/scrollback for a CC pane (`Terminal.scrollLines`, M13.5 turn navigation and its markers) may now do nothing there.
- **Context:** WP4's phone `scroll left` was built on `scrollLines` and answered ok while nothing moved; fixed by sending wheel ticks. Turn navigation was not checked.
- **Suggested action:** check M13.5 turn navigation (⌘↑/⌘↓ turn steps) against a live CC pane in the alternate screen; if it no longer moves, decide whether CC's own scroll keys/wheel replace it.
- **Priority:** medium
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*

## SURFACE-2026-12-19-PROMPT-EXTERNAL-VALUE-DEFERRED-BY-UIW-TYPING-LATCH
- **Source:** feature:build (m21-wp4-input-commands Phase 2)
- **Target level:** product:arch
- **Type:** bug
- **Summary:** `@uiw/react-codemirror` 4.25 holds back an external `value` change for ~200 ms after ANY doc change (its `TYPING_TIMOUT` latch, scheduled on a `setInterval`), so a Prompt send's `setDoc("")` clears the VIEW only after the latch; an edit that lands inside that window (a phone `deliver_text` right after `send_prompt`, or typing within ~200 ms of ⌘↵) appends to the stale view text, and the deferred replace then overwrites the view with "" while React's `doc` keeps the new text.
- **Context:** found writing WP4's send test (the clear landed ~200 ms later). Benign in normal use (dictation and typing are slower than 200 ms), but the view and the stored draft can disagree after such a burst.
- **Suggested action:** clear the view directly in `send` (a CM6 transaction emptying the doc, which also resets the latch) instead of relying on the `value` prop; pin it with a test that sends, then delivers within 50 ms.
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*

## Code-quality findings — m21-wp5-trusted-wifi (2026-12-21)

- **Pointer:** **5 MINOR** remain from the review of `0c2bee7..8644c49` (the MAJOR, the open-coded trusted-network rules, and 2 MINOR, the stale `route`/`arp` comments and `companion_publish`'s misplaced doc, were resolved by task m21-wp5-networks-module; see CHANGELOG 2026-12-21): `scutil` with no timeout in the poll, the log-capture lock in the wrong module, the label cap duplicated in the UI, the offline path's first sheet-open not listening yet, the networks section as inline JSX.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m21-wp5-trusted-wifi — 2026-12-21`.
- **Priority:** low (5 MINOR)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** the offline first-open and the scutil timeout ride with a paydown (WP6 was waived); the rest are one small cleanup.

## Code-quality findings — m21-wp4-input-commands (2026-12-19)

- **Pointer:** **1 MAJOR + 7 MINOR** remain from the review of `287bc0e^..72eeb0f` (the picker-rows and request-deadline MAJORs were fixed at M21 WP5, `0a2bff2`; see CHANGELOG 2026-12-21): MAJOR — the no-block guard renamed around rather than ledgered; MINOR — a second blank check, two restore constants, three named-key lists, `ErrorCode::from_wire` untested, token-length words, a placeholder `activate` reading ok, phone input counted as keystrokes.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m21-wp4-input-commands — 2026-12-19`.
- **Priority:** medium (1 MAJOR), low (7 MINOR)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** a paydown sweep (the guard ledger + the MINORs are independent of each other).

## Code-quality findings — m21-wp2-link-backend-core (2026-12-18)

- **Pointer:** **1 MINOR** remains from the review of `0d8a0cd^..2b0001d` (the 3 MAJORs were fixed at M21 WP3, `d34cfa1`; the write deadline / bounded outbound and the phone-label cap at WP4, `287bc0e`; the port-override branch, the key-write retry and the pairing window without a listener at WP5, `0a2bff2`; see the CHANGELOG): the `tls12` feature vs the "TLS 1.3 only" comment.

  Details: [`workflow-system/state/backlog-quality-findings.md`](backlog-quality-findings.md) → `# m21-wp2-link-backend-core — 2026-12-18`.
- **Priority:** low (1 MINOR)
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
- **Pickup shape:** a paydown sweep (a Cargo.toml comment or a test-dependency move).

## SURFACE-2026-12-21-RUSTDOC-47-BROKEN-INTRA-DOC-LINKS
- **Source:** task:verify (m21-wp5-networks-module)
- **Target level:** task
- **Type:** tech-debt
- **Summary:** `cargo doc --no-deps --document-private-items` with `-W rustdoc::broken_intra_doc_links` reports 47 unresolved links across ~20 Rust modules (most in `time_store`, `cc_session`, `remote_link`, `config_store`, `fs_watch`, `session_state`). Many are `[`tests::…`]` links, which can never resolve outside `cfg(test)`; others name moved or renamed items (`validate_frontend_root`, `LinkRegistry::ensure`, `ConfigError`, `PtyCcSession::kill`). No gate runs rustdoc, so they pass `verify:auto`.
- **Context:** The memory `rustdoc-link-to-a-nonexistent-test-fails-no-gate` records the class; this is its size. A doc link that names a test or a moved item tells the next reader something false, and new ones keep landing unseen. The companion_link module is clean (checked with a planted-link positive control).
- **Suggested action:** One task: fix or unlink the 47 (a `tests::` link becomes backticked plain text naming the test), then decide whether `verify:auto` gains a `cargo doc` step with `-D rustdoc::broken_intra_doc_links` (cost: one doc build, ~a minute incremental).
- **Priority:** low
- **Status:** deferred — carry to next cycle *(M21 close, 2026-12-23)*
