---
shape: temporary-wbs
cycle: backlog-paydown-2026-12-24
created: 2026-12-24
status: in-progress
parent-backlog: workflow-system/state/backlog.md (+ workflow-system/state/backlog-quality-findings.md)
---

# Backlog-Paydown Sweep — 2026-12-24 (post-M21, post-v0.12.1)

> ⚠️ **This is NOT a roadmap milestone.** It reserves no milestone number. **This file is DELETED on
> completion**; see §"Fold back and delete". Do not resync it into `arch.md`.

**Run at:** the clean boundary after `v0.12.1` (`766f94a`). M21 is closed, `wip/` is empty.

**Inventory:** 50 `backlog.md` entries (35 SURFACEs + 15 code-quality pointer groups) and 73 finding
bodies in `backlog-quality-findings.md` (72 Claudesk-local, 1 upstream m12 body).
**Dispositions:** **72 local findings + 14 SURFACEs → Sweep** (9 WPs) · **12 SURFACEs + the m12 pointer
and its body → Delete** (WP1) · **9 SURFACEs → Defer** · nothing buried.

**Mode:** 3 (Autopilot, from the workspace's drive mode). Four items were ruled by the operator
(§Rulings); the defaults taken without asking are in §Defaults.

**ID key:** `SURFACE-2026-` is dropped from every ID. **QF** = body in `backlog-quality-findings.md`
(there the ID continues `-QUALITY-`; that infix is dropped here too). **BL** = a `backlog.md` entry.

## Read before any WP

- **Guards and tests:** mutation-prove each guard change INDIVIDUALLY and name the mutant that now
  dies (`docs/lessons/source-text-guards.md`). Confirm the mutant landed in executable code. Restore
  from a `cp` backup checked by `shasum`, never `git checkout`.
- **Re-anchor by SYMBOL.** Findings date from 2026-11-27 to 2026-12-21; re-check each against today's
  code before fixing it, and grep a retracted claim repo-wide (the finding's list is a floor).
- **Comments-only claims** are proven by the parser-token diff
  (`[[prove-comments-only-diff-via-parser-tokens]]`).
- **Gate:** every `pnpm verify:auto` step, timeout from `runtimes.md`. The webview steps and the Rust
  steps don't depend on each other, so run them as two parallel lanes (done 2026-12-24: 68 s). Run
  every step; never start a second `cargo` against the same `target/`.
- **The first cargo run is cold** (`cargo clean` ran for v0.12.1).
- **WIP slugs:** prefix `paydown-2026-12-24-`.
- **Path:** a **feature** WP runs `/feature-plan` (so the review sees its diff); a **task** WP runs
  `/task-plan`. A WP that changes production behaviour takes the feature path.
- **Never touch the installed app** or its listener; live checks run on `pnpm tauri:dev`.

## Effort anchor

Benchmarked against the 2026-11-27 sweep's WPs and M20/M21's archived WPs: one full
plan → build → ship → review → finalize run is **M**; anything smaller is **S/XS**. Every item here is
S or smaller. WP6, WP8 and WP9 are the biggest, at S–M.

## Disposition model

As in the `util-backlog-paydown` skill. Rule 1 (cheap + safe → always Sweep, no exception) caught
nearly everything. Order: deletions → low risk → high impact → co-location; effort is not a sort key.

## Rulings (operator, 2026-12-24)

- **R1 — the ten mccc copies: DELETE.** mccc accepted them 2026-11-16 and tracks all ten in its own
  backlog (`SURFACE-2026-11-16-CLAUDESK-PAYDOWN-UPSTREAM-ASKS`). This reverses each entry's "stays
  OPEN until mccc applies it".
- **R2 — both supervisor entries: CLOSE, remaining hands-on checks WAIVED (not passed).** Installed
  evidence, from `supervisor-activity.log`: 14 `fired` (v0.7.1 ×4, v0.8.2 ×2, v0.8.3 ×4, v0.10.0 ×1,
  v0.11.1 ×3; latest 2026-12-13) + 4 `recycle-started`; `adjudicator (model)` verdicts on v0.11.1 and
  v0.12.0, which settles the GUI-PATH smoke owed since `1ccf9c4`.
- **R3 — `hook-install-error`: a toast AND a `status-channel.log` line** (WP8).
- **R4 — turn buttons in a fullscreen-TUI pane: DISABLED with a tooltip reason** (WP6).

## Defaults taken without asking (flag any that are wrong)

- **D1 — phone input counted as keystrokes: accept and document.** The finding's worry is refuted by
  the code: `reclassify` uses only the PRESENCE of `KeystrokeActivity` rows (`has_keystrokes`,
  activity marks); `byte_count` weighs nothing, so a 500-line scroll is not "heavy typing". Phone
  input is the operator working.
- **D2 — native time rows for an `agy` workspace: keep and document.** They record human input in
  Claudesk, not an agent turn. The hook-path exclusion stays.
- **D3 — unknown agent → Claude does not clear the unclean flag: fix the DOC**, not the behaviour.
- **D4 — hook-listener stalls: cap the connection.** The root cause now has evidence: all 3 logged
  timeouts are `peer=ssh lines=1` (the forwarded-channel hypothesis). Add a wall-clock cap from accept,
  and a short idle limit once a forwarded peer has delivered its line. No per-session lane.
- **D5 — focus trap: one shared helper** for the new-project sheet and `ConfirmModal`.
- **D6 — Open Folder… before the list loads: disable it** until the first load settles (also on a
  failed load, so it can never stay disabled).
- **D7 — symlinked hooks file: write through to the target**, in both writers.
- **D8 — named-entry write race: document it, no lock;** preserve the file's mode on rewrite.
- **D9 — rustdoc: fix all 47 links, then add the check to `verify:auto`** only if it costs under about
  a minute incremental; otherwise record the measured cost and leave it out.
- **D10 — agy hook cosmetic gaps: assert only the CWD-trace case;** the other two are accepted.
- **D11 — `--max-warnings 0` on `lint`,** once the standing warning is gone.
- **D12 — `tls12`: explain it in the comment;** the feature stays.

## WP1: Bookkeeping ✅ DONE 2026-12-24 (PiP reading carried to the fold-back)  `[impact: Med (de-clutter) · effort: XS · risk: Lowest]` · task

One `**Backlog resolved:**` CHANGELOG line per ID, in the same commit as its deletion.

- **Delete (R1), worded "tracked upstream in mccc's backlog", not "fixed":**
  - BL `09-17-OBSERVABLE-OUTCOME-WRITTEN-FOR-A-SURFACE-A-LATER-PHASE-BUILDS`
  - BL `09-15-WIP-FILES-USE-PROSE-HEADERS-NOT-YAML-FRONTMATTER`
  - BL `08-25-PROBE-CHECK-EXEMPTS-ALREADY-INSTALLED-DEPENDENCIES`
  - BL `08-25-REFUTATION-FROM-TYPINGS-NOT-RUNTIME`
  - BL `08-28-SUPERSEDED-TEXT-IN-DURABLE-DOCS-HAS-NO-CONVENTION`
  - BL `08-26-DELETE-ON-RESOLVE-REWRITE-PATH-SKIPS-THE-DELETE`
  - BL `08-25-OBSERVABLE-OUTCOME-ASSERTED-A-GREEN-GATE-ITS-OWN-PHASE-BREAKS`
  - BL `08-25-A-DELETED-EXPORT-BREAKS-THE-APP-AT-RUNTIME-NOT-JUST-TSC`. ⚠️ `CLAUDE.md` points at this
    entry for its full write-up: re-point it to `docs/lessons/verify-auto-gate.md` (move the runtime
    failure explanation there if it is missing) in the same commit.
  - BL `09-17-REVIEW-QUALITY-DIFF-WINDOW-BREAKS-ON-A-PARKED-FEATURE`
  - the m12-wp1 pointer + QF `08-03-WP1-PHASE2-OBSERVABLE-LEFT-UNAMENDED`
- **Delete (fixed upstream 2026-11-16, mccc `755d1db`):** BL
  `09-12-THE-TWO-UPSTREAM-COPIES-OF-THE-FEATURE-GRAPH-DISAGREE`.
- **Delete (R2):** BL `09-14-SUPERVISOR-NEVER-OBSERVED-FIRING-IN-A-LIVE-SESSION`, BL
  `09-15-SUPERVISOR-DOGFEEDBACK-BATCH-1`. The CHANGELOG lines say WAIVED and list what was never seen
  (Esc on an injected turn, another app focused, ESCALATE → no fire, the mid-typing checks).
- **Read, then close or keep:** BL `12-18-PIP-STUCK-ON-ONE-DESKTOP`. First reading 2026-12-24 ~12:00 on
  the installed v0.12.1 (up since 10:51): the PiP lists all 4 user Spaces. The entry asks for a working
  day of desktop switching, so take a second reading (recipe: `pip-stuck-on-one-desktop.md` →
  Appendix) at least several hours later; all 4 again → close.

## WP2: Comments and docs only ✅ DONE 2026-12-24  `[impact: Med · effort: S · risk: Lowest]` · task

No executable change. ⚠️ Keep the RUSTDOC gate step (D9) in its own commit: it is the one exception.

- **Stale claims:** QF `12-02-UNKNOWN-AGENT-REVERSAL-STALE-COMMENTS` (**MAJOR**, D3) · QF
  `12-02-TRANSCRIPT-GATE-COMMENT-CONTRADICTS` · QF `12-03-AGY-HOOK-HEADER-NAMES-A-GHOST-MODULE` · QF
  `11-27-HOST-STORE-RETRY-NEEDS-A-LATER-SUBSCRIBER` · QF `11-27-WP8-PROJECT-LABEL-SECOND-DERIVATION` ·
  QF `11-27-WP10-FORGET-MASTER-WINDOW-UNDOCUMENTED` · QF
  `11-27-WP10-ORPHANED-MASTERS-DOC-SAYS-DIRECTLY-UNDER` · QF `11-27-WP6-CHECKRESULT-NAME-DOC-OMITS-ZSH-127`
  · QF `12-18-WP2-RUSTLS-TLS12-FEATURE-VS-COMMENT` (D12)
- **Arch + project docs:** QF `11-27-WP9-ARCH-SPAWNTARGET-PARENT-STALE` · QF
  `12-02-ARCH-SUPERSEDED-LINE-KEPT` · QF `12-02-IS-NONE-OR-RAISES-MSRV` (`CLAUDE.md` → ≥1.82) · QF
  `12-02-RUNTIMES-PRIOR-BULLETS-PER-RUN` (177 `Prior` bullets; collapse to the file's own schema)
- **Decisions to write into `arch/time-analytics.md`:** QF `12-19-WP4-PHONE-INPUT-COUNTS-AS-KEYSTROKES`
  (D1) · BL `12-03-TIME-NATIVE-ROWS-RECORDED-FOR-AN-AGY-WORKSPACE` (D2)
- **Formatting:** QF `11-27-WP5-DOC-LINES-PAST-WRAP-WIDTH` · QF `11-27-WP6-RENAME-LEFT-LONG-DOC-LINES`
- **Rustdoc:** BL `12-21-RUSTDOC-47-BROKEN-INTRA-DOC-LINKS` (D9)

## WP3: Frontend tests, guards and lint ✅ DONE 2026-12-24  `[impact: Med · effort: S · risk: Low]` · task

- **Flakes:** BL `11-27-APPBOOT-PIP-MOUNT-TEST-FLAKY-UNDER-GATE-LOAD` · BL
  `12-19-PROMPT-FOCUS-CHORD-LIVE-TEST-COLD-CACHE-FLAKE`. Bounded wait-fors, not longer sleeps.
- **Wrong-shape test:** QF `11-27-STRICTMODE-TEST-FAKES-A-SYNC-THROW-NOT-THE-REAL-REJECTION` (**MAJOR**)
- **Guard precision:** QF `11-27-LISTENER-COUNT-REGEX-MISSES-INFERRED-CALLS` · QF
  `12-02-CORE-PASSER-GUARD-EXCLUDES-AUTORESUMEFIRE` · QF `12-04-AGENT-TIER-GUARD-REPINS-SUBJECT-TOTAL`
  · QF `12-04-OPEN-FOLDER-GUARDS-KEYED-ON-LOCAL-NAME`
- **Lint:** BL `12-15-XTERMPANE-SPREAD-DEPS-LINT-WARNING` (D11)
- **Typed workflow table:** BL `09-12-ONE-TRANSITION-HAS-NO-PAUSE-POLICY-ROW-UPSTREAM`. Upstream now has
  `report → triage (I2) | PAUSE`, but our table still reports `no-row-upstream`. Add the row, update the
  coverage counts in `workflowMachineLookup.test.ts` and the comments in `lookup.ts`. The supervisor
  withholds before and after; only the reason changes. Re-diff the rest of the table against
  `transitions.md` while there.

## WP4: Rust tests and guards ✅ DONE 2026-12-24  `[impact: Med · effort: S · risk: Low]` · task

- **Flake:** BL `11-27-UNIDENTIFIED-RUST-LIB-TEST-FLAKE`. The named suspect is `agy_hook_pl_output`
  hitting its own SIGALRM under load. Fix that, then loop the lib binary printing failing names only.
- **agy hook script tests:** QF `12-03-TWO-AGY-SOCKET-HARNESSES` · BL `12-02-AGY-HOOK-COSMETIC-GUARD-GAPS`
  (D10)
- **Guard precision:** QF `11-27-WP10-STATUS-FUNNEL-GUARD-BLIND-SPOTS` · QF
  `11-27-WP10-FUNNEL-GUARD-ABOVE-USE-LINES` · QF `11-27-WP8-CLOSE-NOT-ENDED-MIRROR-WHOLE-FILE-CONTAINS`
  · QF `11-27-WP6-REMOTE-READ-ASSERT-WEAKER-THAN-ITS-COMMENT`
- **Readability:** QF `12-02-WP5-TEST-CALLSITE-CHURN` (last; mechanical, token-diffed)

## WP5: Picker and dialogs ✅ DONE 2026-12-24  `[impact: Med–High · effort: S · risk: Low–Med]` · feature

- QF `12-02-AGENT-SWITCH-DROPS-RESTORE-ANNOUNCEMENT` (**MAJOR**, the sweep's one confirmed user-facing
  bug: a missed auto-resume) + BL `12-02-PROFILE-SWITCH-LEAVES-STALE-ANNOUNCEMENT`: one rule, used by
  both handlers, that drops only a `continue` entry.
- QF `11-27-RESTOREFOCUS-FALLBACK-USES-TEST-HOOK-SELECTOR` (**MAJOR**), with a real `XtermPane` mount.
- QF `12-04-SHEET-ROUTES-ON-PRE-LOAD-RECENTS` (D6)
- QF `12-04-SHEET-ARIA-MODAL-WITHOUT-FOCUS-TRAP` (D5; check live, since jsdom ignores `inert`)
- QF `12-04-DRIVE-MODE-SELECT-OPTIONS-TRIPLICATED` · QF `12-02-SWITCH-LOSSES-COMPUTED-TWICE`

## WP6: Workspace pane, prompt and notices ✅ DONE 2026-12-24  `[impact: Med · effort: S–M · risk: Low–Med]` · feature

- BL `12-19-CC-ALTERNATE-SCREEN-VS-XTERM-VIEWPORT-FEATURES` (R4). ⚠️ **The entry's premise is narrower
  than it says.** Measured 2026-12-24 on CC 2.1.358: `tui: "fullscreen"` enters the alternate screen
  with mouse tracking; `tui: "default"` does neither. Confirm live in both modes that the turn buttons
  work in one and do nothing in the other BEFORE changing them (`claude-original-dev` is on
  fullscreen). Read the buffer type at run time, never the setting. Correct "CC draws in xterm's
  ALTERNATE screen" in `CLAUDE.md`, `closed-cycles-m21.md`, `arch/companion-link.md`,
  `terminalScroll.ts`, and the opposite "NEVER used" claim in `XtermPane.tsx`.
- BL `12-19-PROMPT-EXTERNAL-VALUE-DEFERRED-BY-UIW-TYPING-LATCH`
- QF `11-27-WP8-TOAST-STACK-GAPS-BLOCK-CLICKS`
- QF `11-27-WP8-OSC52-FAILURE-SINK-OPTIONAL` · QF `11-27-WP8-OSC52TEXT-TEST-ONLY-WRAPPER`
- QF `11-27-WP8-OPENTIMENOTICE-DUPLICATES-TOAST-TYPES` · QF `11-27-WP8-FIRERUN-INJECT-WIDENED-TO-UNKNOWN`
- QF `12-02-SURFACES-CAPS-MAPPING-LOSSY` · QF `12-02-RIGHTPANEL-SURFACES-UNDEFINED-AGENT`
- QF `11-27-WORKSPACE-REDUNDANT-WORKFLOW-DERIVATION` · QF `11-27-DRIFT-COPY-UNEVEN-ORIGIN-WORDING`

## WP7: Companion link ✅ DONE 2026-12-24  `[impact: Med · effort: S · risk: Low–Med]` · feature

Live checks use `tooling/companion-client/`, never the operator's phone.

- QF `12-19-WP4-NO-BLOCK-GUARD-RENAME-NOT-LEDGERED` (**MAJOR**)
- **Trusted Wi-Fi:** QF `12-21-WP5-OFFLINE-FIRST-OPEN-NOT-LISTENING` · QF
  `12-21-WP5-SCUTIL-NO-TIMEOUT-STALLS-POLL` · QF `12-21-WP5-LOG-CAPTURE-SERIAL-IN-WRONG-MODULE` · QF
  `12-21-WP5-LABEL-CAP-DUPLICATED` · QF `12-21-WP5-NETWORKS-SECTION-INLINE-JSX`
- **Commands:** QF `12-19-WP4-SEND-PROMPT-SECOND-BLANK-CHECK` · QF
  `12-19-WP4-RESTORE-COMMAND-TWO-CONSTANTS` · QF `12-19-WP4-NAMED-KEYS-THREE-LISTS` · QF
  `12-19-WP4-ERRORCODE-FROM-WIRE-UNTESTED` · QF `12-19-WP4-TOKEN-TOO-LONG-WORDS` · QF
  `12-19-WP4-PLACEHOLDER-ACTIVATE-READS-OK`

## WP8: Status channel: hook install and listener ✅ DONE 2026-12-24  `[impact: High · effort: S–M · risk: Med]` · feature

Every status dot depends on this path. Tests first; check with the real hook script at the dev socket.

- **Install:** QF `12-03-HOOK-INSTALL-ERROR-HAS-NO-SUBSCRIBER` (**MAJOR**, R3). The error can precede the
  webview, so hold it as backend state the frontend reads on mount · BL
  `12-02-HOOK-INSTALL-REPLACES-A-SYMLINKED-HOOKS-FILE` (D7) · QF
  `12-03-NAMED-ENTRY-DUPLICATE-CHECK-ONLY-FIRST` · QF `12-03-NAMED-ENTRY-RMW-RACE-UNDOCUMENTED` (D8).
  ⚠️ Test in a sandboxed `$HOME`; never against the real `~/.claude/settings.json`.
- **Listener:** QF `11-27-HOOK-LISTENER-STALLS-STILL-ADD-UP` (**MAJOR**, D4) · QF
  `11-27-PEER-TRY-CLONE-ON-EVERY-CONNECTION` · QF `11-27-EINVAL-CALL-SITE-UNPINNED` · QF
  `11-27-HOOKSOCK-LINES-COUNTS-GARBAGE` · QF `11-27-THIRD-NOW-MS-HELPER` · QF
  `11-27-STATUS-LOG-WRITER-LIST-STALE`
- **Broadcaster:** QF `11-27-WP10-DRAIN-LOOP-SECOND-TRY-STATE` · QF
  `11-27-WP10-LINK-EDGE-EMIT-IGNORES-FAILURE` (after WP4's funnel-guard change)

## WP9: Session spawn and agent rules ✅ DONE 2026-12-24  `[impact: Med–High · effort: S–M · risk: Med]` · feature

Structural, no intended behaviour change. The spawn caller guards pin exact text: re-spell them in the
same change.

- QF `12-02-CONTINUE-RULE-DUPLICATED-IN-ANNOUNCE` (**MAJOR**) + BL
  `12-02-ANNOUNCE-NO-STAT-PROPERTY-UNTESTED` (same function)
- QF `12-02-AGENT-TAG-VALIDATED-PER-CONSUMER` (**MAJOR**): parse once at the wire boundary; the four
  existing tests are the net.
- QF `11-27-WP9-DRIVE-MODE-WIRE-THIRD-COPY` · QF `11-27-WP9-ENV-DRIVE-MODE-LOOKUP-TWICE`
- QF `11-27-WP9-SPAWN-PARALLEL-TARGET-MATCHES` · QF `12-02-SPAWN-RE-RESOLVES-HOME-AND-DATA-DIR` · QF
  `11-27-WP9-GUARD-FAILURE-MESSAGES-DUMP-BODY`

## Scope: what is NOT swept (anchors intact)

| Item (BL) | Disposition | Anchor / reason |
|---|---|---|
| `11-09-F10B-MEASUREMENT-COUNTS-A-CORRECT-FSD-CHAIN-AS-A-STOP` | Defer, upstream | sent 2026-11-27; still open in mccc's inbox, untriaged |
| `11-20-INSTALL-SH-RERUN-DELETES-AN-EXISTING-CLAUDE-MD-BAK` | Defer, upstream | same message |
| `09-28-IS-TURN-START-FIRES-ON-MID-TURN-DEQUEUES` | Defer, upstream-blocked | anthropics/claude-code#105187 |
| `09-15-STAGING-AREA-FOR-PROMPT-INPUT` | Defer, operator-owned | reopens only on an operator dictation report |
| `11-04-REOPENED-WORKSPACE-CC-PANE-NEVER-PAINTS` | Defer, watch | an installed-build sighting |
| `08-21-STATUS-PATH-KEYS-ON-CWD-ALONE-COLLAPSING-SESSIONS` | Defer, trigger | first real two-sessions-per-repo use |
| `08-18-GUARD-VOCABULARY-MISSES-RECYCLE-AND-SESSION` | Defer, trigger | a surface that first needs its own guard arm |
| `09-18-DOC-COUNT-NEEDS-A-GENERATOR-NOT-A-DETECTOR` | Defer, trigger | "if this drifts again" |
| `07-31-EDITOR-MINIMAP-STALE-ON-FILE-UPDATE` | Defer, feature-sized | a `drawLine` rewrite |

The Deletes are listed in WP1. `/util-prune-claude-md` is its own step after this sweep.

## Fold back and delete (on completion)

1. Every WP's findings have a `**Backlog resolved:**` line, and their bodies were deleted in the same
   commit. A pointer stub goes with its group's last finding; a group split across WPs has its stub
   rewritten to the remaining findings each time.
2. After the sweep `backlog.md` holds only the nine Defer rows (plus the PiP entry if its second reading
   failed, plus anything new), and `backlog-quality-findings.md` holds only new findings.
3. Take the PiP's last reading (WP1; readings at 12:06 and 12:08 on 2026-12-24 both showed all 4
   desktops) and close or keep its entry.
4. Carry any surviving obligation into its backlog entry, not into this file. WP8's installed-build
   check (a Finder launch) rides the next `/release`.
5. Delete this file: `chore(paydown-2026-12-24): fold back and delete the sweep WBS`.
