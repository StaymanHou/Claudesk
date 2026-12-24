<!-- Part of the Claudesk architecture set. Index + load-bearing constraints: ../arch.md -->
# Session resumption & drive mode

Opening a workspace now fires the correct resumption command by itself and **announces it before you
click**, and a project can pin the workflow drive mode its CC session runs under. Shipped as 8 work
packages (WP1 → WP2 → WP3 → WP4a → WP4b → WP4c → WP4d → WP5), fully serial.

⚠️ **This milestone was RE-DESIGNED at decomposition and again at WP4, both times because a
documented premise did not survive contact with the machine.** The as-built design below is the
authority; `roadmap.md`'s M12 block carries the same corrections. The two refuted designs are
deliberately *recorded* rather than deleted, because both read as perfectly reasonable.

### The two signals (⚠️ TWO, not three — and precedence is REVERSED from the original spec)

| # | Condition | Action | Kind | Trigger |
|---|---|---|---|---|
| 1 | Unclean-exit flag set | **`--continue` CLI flag** | argv, at spawn | AUTO |
| 2 | `workflow-system/state/.session.md` present | `/session-restore` | PTY inject, ~1500 ms later | AUTO |
| 3 | Neither | *(nothing)* | — | MANUAL — a `/session-start` button in the workspace header |

- **⚠️ `/session-start` is NEVER auto-fired.** The original three-branch spec's middle arm keyed on
  *"does CC have a resumable conversation for this dir?"* — **unqueryable** (`claude --help` exposes
  `-c/--continue` and `-r/--resume` to *act*, nothing to *ask*) and **permanently true** (the
  transcript store never prunes; 194 transcripts for this project, and a throwaway scratch repo had
  5). As specced it would have starved the fresh-start path forever.
- **⚠️ Arm 1 is the `--continue` FLAG, not a typed `/resume`.** A bare `/resume` opens an
  *interactive session picker* (WP1 probe), which would strand the operator in a modal on every
  unclean re-open. The two arms therefore differ **in kind** — argv at spawn vs. PTY injection —
  which is why `predictAction` returns a **tagged union**, not a string.
- **⚠️ Precedence: the unclean flag BEATS `.session.md`** — the reverse of the original spec. The
  flag is an explicit user signal; `.session.md` is semi-automated. Mutation-proven in
  `predictAction.ts`; a future reader will otherwise "fix" it back.
- **The flag deletes the unknown instead of solving it** (design prior
  `prefer-an-explicit-user-signal-over-an-unobservable-inference`): it is **DEFAULT-SET on workspace
  open** and cleared **only** by a clean exit, so a power loss — which runs no code — and a button
  click produce **identical state**. The design fails toward "resume the mid-flight workflow."

### The unclean-exit flag: its own store, keyed canonically

`session-state.json` in the per-identity `app_data_dir()` — a path→bool map where **ABSENT MEANS
CLEAN** (clearing removes the key; an absent file is the correct cold-start state). Third instance of
an established pattern (`status_log` already owns a small machine-local file in the same dir), so
dev/prod isolation comes free.

- **⚠️ A field on `Project` was disqualified by a LOST-UPDATE hazard, not byte cost.** Every
  `projects.json` write is a whole-file read-modify-write, and set-on-open is co-triggered by the
  *same click* as the recency stamp — whichever lands last silently discards the other's field, and
  **losing the flag silently disables auto-resume.** `settings.json` was mechanically fine but
  rejected on **category**: that file is user preferences behind `⌘,`; this is machine-local session
  state the user never sets or reads. Reopen only if `projects.json` writes stop being whole-file RMW
  (`SURFACE-2026-08-03-PROJECTS-JSON-WRITERS-ARE-WHOLE-FILE-RMW` remains open).
- **⚠️ Every read/write MUST go through `key_for()`** (`session_state/mod.rs`), which canonicalizes:
  app-quit reads canonicalized `WorkspaceRegistry` paths while spawn receives the frontend's raw
  `projectPath`. A new reader that skips it silently matches nothing — no error, just a flag that
  never fires.
- **`consume(map, path)`** returns the prior value **and** clears, so an arm fires at most once per
  unclean exit. **Clearing is OPT-IN PER ROUTE** (`CleanExitRoute` + `session_state_mark_clean`),
  never a side effect of teardown — `cc-exit-<sid>` fires for *every* teardown including the ⏸, and
  `cc_kill` fires from `XtermPane`'s unmount (which also runs on StrictMode remounts).
- **⚠️ THREE routes shipped, not four.** `/exit` was a **dead variant** — declared in the Rust enum,
  the TS union, and round-tripping in two suites, called by nothing — and was removed at review. A
  typed `/exit` leaves the workspace OPEN with a "Session ended" overlay, so there is no close to
  clear on. ⚠️ **RULED 2026-09-23 (operator, paydown R4): a typed `/exit` is NOT a clean exit,
  and that is the intended behavior, not a gap.** The flag is not yet decidable at that moment: the
  workspace stays open, and Relaunch starts a new session. It resolves correctly at whatever close
  follows (× clears it; a quit or crash leaves it set, and the next open offers `--continue`). **Do
  not wire an `ended`-transition clear** without reopening this ruling. The two rejected
  alternatives were clear-on-`ended`, and clear-on-`ended` plus re-set-on-Relaunch (the retired
  `SURFACE-2026-08-03-TYPED-EXIT-LEAVES-THE-UNCLEAN-FLAG-SET`). **The generalizable lesson:
  enumerating routes as data made the SET exhaustive and testable, but nothing tested that each
  member had a CALLER — and the exhaustiveness test's green read as coverage.**
- **⚠️ M13 WP3 closed the one remaining caller-less variant — the count did NOT change.**
  `RecycleSession` was declared at M12 WP2 *ahead of* the feature (deliberately, so M13 would inherit
  the contract rather than rediscover it), which made it the same shape the `/exit` bullet above
  warns about: a member of an exhaustive, tested set with no production caller. WP3 gave it one
  (`recycleSession.ts` → `markSessionClean(projectPath, "recycle-session")`). So the set is still
  **three**, and all three clean-exit *routes* are now live. ⚠️ **Be precise about `AppQuit`,
  though:** the app-quit clean exit is real and implemented, but **in Rust** — `perform_quit_teardown`
  (`lib.rs`) calls `session_state::clear_and_persist` **directly**, bypassing the enum — so the
  `AppQuit` *variant* still has no caller that routes through it, and nothing sends its `"app-quit"`
  wire name outside type declarations. **Two writers by design** (`session_state_mark_clean` over IPC
  for the frontend routes; `clear_and_persist` in-process for quit), which is exactly what makes a
  caller audit of one mechanism generalize wrongly to the other. ⚠️ **The lesson survives unchanged and was re-confirmed, not
  retired** — M13 WP1 hit the identical shape again while auditing this very flag, mis-reporting
  `AppQuit` as caller-less and **retracting the finding before any code changed** (the sweep had
  audited one mechanism's callers and generalized to a second writer that does not use it).
- **⚠️ Recycle's clear fires ONLY on the success arm, and its ORDER is load-bearing.**
  `markSessionClean` runs at step 4, **before** the kill at step 5 — so a crash between the two
  leaves the flag CLEAR on a session that never respawned (benign: the handoff is on disk and
  `.session.md` drives the next open), whereas the reverse order risks a flag left SET after a clean
  handoff, which is the spurious `--continue` the clear exists to prevent. The failure arm returns
  *before* the clear, which is why a refused handoff correctly leaves the flag set.
- **⚠️ THE STEP-6 SETTLE MUST FOLLOW `awaitFreshSessionId()`, NOT PRECEDE IT** (fixed 2026-08-19;
  shipped wrong in v0.3.3 and hit on first real use). `relaunch()` only *dispatches* the respawn —
  the fresh session id arrives asynchronously, pushed through `XtermPane` → `App` state → the prop →
  the ref the caller polls. A settle placed before that await therefore runs **concurrently with the
  spawn**, and the window that actually protects the injection is only what remains once the id
  lands: near zero on a cold or loaded spawn. The symptom is M12's measured 0 ms mode — the restore
  typed into CC's input box with the autocomplete open, `\r` not acting as Enter, **never executed**.
  ⚠️ **The delay was never missing, so a bigger number is not the fix**: under the old ordering a
  larger value partly buys more spawn-wait rather than more settle. ⚠️ **And do NOT raise the shared
  `INJECT_SETTLE_MS`** — the auto-resume arm is correct precisely because its timer starts when the
  pane is *already* spawned (same constant, different starting line). Re-measured 2026-08-19 on
  CC 2.1.235, 5 cold spawns per arm: 350 ms **NOT-EXECUTED 5/5** (M12 recorded that row as *flaky*
  1/5 — the cliff moved **up**), 700/1000/1500 ms EXECUTED 5/5, so 1500 ms keeps a 2-3x margin and
  stays shared. ⚠️ The suite could not see the defect because the settle was a bare inline `sleep()`
  logging no effect; it is now an injectable `settle` seam whose position the ordered-sequence
  assertion pins. **Do not collapse it back to an inline sleep** — that re-blinds the assertion.
- **⚠️ Recycle is ABORTABLE, and the abort's flag semantics are a DECIDED asymmetry — not an
  accident of where the await sits** (2026-08-19, paydown WP7 / ruling D1). The operation runs up to
  `RECYCLE_TIMEOUT_MS` (180s) and its caller genuinely unmounts when the operator closes the
  workspace, so `RecycleInputs.signal` is checked at three points: after the completion wait, between
  the clean mark and the respawn, and after the settle. **On abort after a successful handoff but
  before the respawn, the clean mark STAYS.** The handoff really did complete and `.session.md` is on
  disk, so `--continue` would resume an already-cleanly-handed-off conversation; what the next open
  *should* do is read that handoff, which a CLEAR flag is exactly what makes it do. ⚠️ There is
  deliberately still **no `mark_unclean` primitive** — this site is precisely where one looks
  tempting, and a mutant adding an undo here is caught by a test rather than passing silently.
  Before this, closing a workspace mid-Recycle cleared the flag and then `relaunch()`
  (`() => ccPaneRef.current?.relaunch()`) **silently no-opped on the nulled ref**, so the next open
  announced nothing where it should have offered `--continue`. ⚠️ M15's context-pressure caller fires
  with **no human watching**, which is what widened this from a rare race to unattended silent flag
  corruption. The abort is proven **at the caller** in its own file (`recycleAbortOnUnmount.test.ts`),
  not only in the operation — `recycleMachine.ts` was already correct and already proven when the
  defect shipped, which is the standing "proves the MACHINE, not its CALLER" trap.
- **⚠️ A live post-Recycle flag reads `true`, and that is NOT a missed clear** (verified end-to-end
  2026-08-18, M13 WP4 Phase 3). Setting is owned by the spawn path — there is deliberately **no**
  `mark_unclean` command — so Recycle's own respawn re-sets the flag for the now-live session
  immediately after clearing it. The consume-before-set ordering is pinned by
  `consume_before_set_or_nothing_ever_resumes` (`cc_session/mod.rs`). **The operator-visible
  consequence is the only honest observable:** a cleared project announces **nothing** on reopen.
  Reading the raw flag right after a recycle and concluding the clear failed is the available trap.

### ⚠️ The inject arm withholds on a folder Claude Code has not trusted (paydown-2026-11-08 WP5)

On a never-trusted folder CC opens on "Quick safety check … trust this folder?", whose **default is
"No, exit"**: the `\r` ending an injected `/session-restore` picked it and CC quit, losing the session.
**As built (ruling R1, default D4):** the fire (`autoResumeFire.ts` → `fireAutoResume`) reads CC's own
trust record at FIRE time, then decides through `shouldInject` (its `trusted` term) with a fresh
cancellation read. Untrusted or any doubt → nothing typed; the operator trusts, then types it.
✅ **M18 WP2 (2026-11-18): the same withhold for CC's bypass-permissions warning.** A bypass-mode CC on
an account (or profile) that never accepted "WARNING: Claude Code running in Bypass Permissions mode"
opens on it, cursor on "No, exit". The fire reads a second boolean, `bypass_dialog_cleared`
(`src-tauri/src/bypass_prompt/`), and `shouldInject` gained a `bypassCleared` term. Read it with the
probe facts in that module's docs (CC 2.1.327, local and the mini):
- **The session's own spawn decides whether the warning can show.** `RegisteredSession.permission`
  records what the argv carried (`SpawnPermission`): `Flag(bypassPermissions)` needs the key;
  any other flag never shows it, even over a bypass `defaultMode`; `Unflagged` (a profile spawn) follows
  the profile's `permissions.defaultMode`; `NoStart` (a remote reattach, a shell) shows nothing.
- **What clears it:** `"skipDangerousModePermissionPrompt": true` (a JSON boolean) in
  `~/.claude/settings.json`, or the profile's `$CLAUDE_CONFIG_DIR/settings.json`. ⚠️ Inside `~/.claude/`,
  unlike the trust record. A REMOTE row is answered from the open check's exec (`BYPASS_ACCEPTED`, kept per
  key in `LinkRegistry::open_bypass`, overwritten by every check like the trust answer). ⚠️ **Accepted
  gap** (operator, 2026-11-18): a `true` in the project's `.claude/settings.local.json` also clears it and
  is not read, so such a project withholds (one typed command).
- **It is said, local AND remote** (decision D-2): nothing in the picker predicts it, so `withheldNotice`
  gives a toast for any row, naming the dialog's "No, exit" default and the fix ("Pick "Yes, I accept",
  then type /session-restore"). When both dialogs apply, the notice names the trust dialog first (it comes
  first). A local trust withhold alone stays silent, as before.
- **Recycle too** (decision D-3): its restore reads the fresh session's answer after the settle; a
  withheld restore is the existing `restore-not-injected` ("Recycled, but /session-restore was not sent: …
  Run /session-restore yourself.").

- **The record:** `projects[<physical path>].hasTrustDialogAccepted`, in `$HOME/.claude.json` for the
  default profile (⚠️ a SIBLING of `~/.claude/`, not inside it) or `$CLAUDE_CONFIG_DIR/.claude.json` for
  a profile — `folder_trust::claude_json_path` over `config_store::profiles::ConfigTarget`, resolved by
  the session's LIVE profile (`config_store::commands::live_config_target`, shared with `transcript_tail`).
- **⚠️ CC trusts by ANCESTOR WALK** (probed at CC 2.1.319): trusted ⇔ the canonical path OR ANY ancestor
  is `true`; a nearer `false` does NOT override a farther `true`. An exact-key lookup would wrongly
  withhold everything nested under a trusted folder. Probe table: the archived WIP
  `paydown-2026-11-08-wp5-auto-resume-folder-trust.md` → "Probe outcomes".
- **The announcement says so before the click:** `announce::apply_trust` rewrites an untrusted restore
  row to the wire value `"restore-manual"` (SAME inject action — the fire-time read stays the authority).
  The row shows a plain amber `/session-restore` (no `↻`, no `⊘`: both doors type nothing), and the
  header indicator reads "type /session-restore after trusting".
- **The `--continue` arm is unaffected** (spawn argv, never typed); and a never-trusted folder has no
  transcript, so `resolve_agent_resume`'s transcript check drops `--continue` there anyway.

### The announcement: a prediction, never the input to the action

`picker_announce_actions` is a **new sibling command**, one call for the whole list, **zero per-row IPC**,
gate-checked **server-side**. ⚠️ Deliberately *not* a widening of `list_projects`: two of its three
consumers use only `projects.length`, so widening would make both pay N filesystem stats to learn a
number (pinned by `listProjectsConsumers.test.ts`).

- **When it is read:** at picker open, and again after an agent or profile change on any row. That
  change clears the row's unclean flag, so its `continue` entry goes at once (`withoutContinue`, only
  `continue`). ⚠️ The re-read is needed because the flag beats `.session.md`: a restore can be hidden
  under the entry just dropped. Only the newest read applies (paydown-2026-12-24 WP5).
- **⚠️ Staleness is display-only and self-correcting, because THE CLICK PATH RE-DERIVES.**
  `.session.md` can vanish while the picker is open (`/session-restore` deletes it at its own step 7
  — observed live). Worst case is a label that promised an action and nothing firing, **never a wrong
  action.** `actionForIntent` is the enforcement point.
- **One conditional governs both the label and the door** (`rowAffordances`), so the component cannot
  render a door without a label. ⚠️ Since WP5 a MANUAL (untrusted) row has the label and NO door.
- **⚠️ The `⊘` no-fire door shipped NESTED-and-defended, not as a sibling `⏵`** — a
  `<span role="button" tabindex="0">` inside the open `<button>`'s gutter, guarded by
  `stopPropagation` on **both** pointerdown and click plus an Enter/Space mirror, verified live to
  hit-test to itself. `isSiblingOfOpenButton` does **NOT** protect it (that predicate is
  `cell !== "open"`, tautological for a nested element). The planned and as-built solutions
  deliberately DIFFER; do not "correct" it back.

### ⚠️ THE GATE APPLIES PER ARM, NOT PER FEATURE

| arm | reads | gated? |
|---|---|---|
| `{kind:"argv"}` — `--continue` | `session-state.json` (Claudesk's own store) | **NO** |
| `{kind:"inject"}` — `/session-restore` | `workflow-system/state/.session.md` | **YES** |

The discriminator is **applicability**, which is what
`gate-substrate-dependent-feature-class-behind-default-off-opt-in` actually keys on — never audience
size. Nothing in the `--continue` arm touches `~/.claude/skills/` or `workflow-system/`, so it serves
**every** Claude Code user and gating it was a mis-application of the prior. Applied in **two**
independent places that must agree: `armAvailable` (`announceRow.ts`) and `arm_available`
(`src-tauri/src/announce/mod.rs`). Both branch on the action's **`kind`**, never on its label or wire
string.

⚠️ **This is the one thing WP5's guard arm exists to protect, and it is easy to get backwards** — see
"The OFF-invariant guard's fourth arm" below.

### The drive-mode signal: a SIGNAL, not a store

**The vocabulary — the four wire strings, and they are load-bearing.** `DRIVE_MODES`
(`src/cc/driveMode.ts`) is the single source of truth; upstream authority is the companion
workflow-system's `transitions.md`.

| wire string | mode | pause behaviour (per `transitions.md`) |
|---|---|---|
| `stepping` | 1 — Stepping | pause after every skill |
| `orchestrated` | 2 — Orchestrated | standard policy |
| `autopilot` | 3 — Autopilot | pause only at `verify-human` |
| `fsd` | 4 — FSD | no stops; `verify-human` skipped |

⚠️ **`full-autopilot` and `step-by-step` are the WRONG GUESSES** — no workflow skill recognizes
either, and a bad string **fails serde on read and takes the whole project list down**. That
severity is why the picker cell and the workspace readout are both a native `<select>` over this
**closed** set, and why `modelOverride.ts`'s open-string "do NOT validate" rule must **not** be
generalized here. Pinned by a test that fails if any of the four goes unmentioned in this document
(`src/cc/__tests__/driveMode.test.ts`) — added at the M13.5 close, when three of the four were
absent from this very file.

⚠️ **THE DELIVERABLE IS A SIGNAL.** A persisted `drive_mode` **already existed on disk in 93% of
manual restores and was already ignored 74% of the time**, so storing it somewhere new accomplishes
nothing on its own. The mechanism, **proven live** at M12 (per `[[cc-hook-capture-beats-docs]]`, not
from docs): an **env-var-gated `UserPromptSubmit` hook returning `additionalContext`** that tells the
model the workspace's mode.

⚠️ **CORRECTED 2026-11-02 (M16.5 WP5 task 5.8): the line no longer makes `/session-restore` SKIP its
menu.** M12 proved the skip on short, cold contexts. On 2026-11-02 two restores in two Claudesk
workspaces (`claudesk`, `mbt-copilot`) both read the line, correctly showed the reported mode as
"current", and then presented the menu anyway. The skills read the line for the **value** but not
as permission to **skip**; the skip had rested on the model inferring it, and that inference
decayed (the same prose-decay class as M15). The fix is an explicit rule IN the skills (see the
reversed constraint below), requested from mccc in
`workflow-system/outbox/HANDOFF-to-mccc-2026-11-02-drive-mode-picker.md` (also: make the picker
`AskUserQuestion` point-and-select). Until mccc ships it, expect the menu, pre-set to the right mode.

```
picker cell  →  projects.json (default_drive_mode)  →  CLAUDESK_DRIVE_MODE on the CC spawn
             →  claudesk-hook.pl emits additionalContext on UserPromptSubmit  →  the skill reads it
```

- **⚠️ The WIP-frontmatter mirror was REJECTED, not built.** `/session-restore` **deletes**
  `.session.md` at step 7 and `feature-finalize` **archives** the WIP file, so at the exact moment a
  new WP starts there is nothing to mirror into — and five WIP templates never declare the field.
  **Claudesk does NOT write into `workflow-system/`**; it reads that world (M11's docs viewer is
  read-only and M12 did not change that). Core Principle 2's arrow was backwards and is corrected.
- **⚠️ REVERSED 2026-11-02 (operator) — this WAS "HARD CONSTRAINT — ZERO companion-repo change".**
  It held that `/session-restore`'s re-prompt is correct for a plain-CLI user and must not change,
  and that the distinguishing fact is the CALLER, not the skill. The first half still holds and the
  reversal keeps it: the skip is gated on the Claudesk line being present, which a bare terminal
  never has (the hook emits nothing without `CLAUDESK_DRIVE_MODE`). What is reversed is "zero change
  in mccc": the skills now carry an explicit "skip when the Claudesk line is present" rule, because
  the inference the zero-change design relied on stopped happening (see the correction above).
  ⚠️ The hook sentence itself stays **fact-only** (`claudesk-hook.pl`: a prohibition is right at turn
  1 and wrong at turn 60). The rule lives in the skills, which own what a drive mode MEANS.
- **`additionalContext` MUST nest under `hookSpecificOutput` with `hookEventName`** — top-level is
  rejected at runtime. Chosen **per-turn** (`UserPromptSubmit`) over one-shot (`SessionStart`)
  because a `SessionStart` injection lands once at position 0 and decays as the session grows.
- **⚠️ The env var is the ONLY possible Claudesk marker.** `cwd`-based hook correlation
  (`status_broadcaster::resolve_cwd`, longest-ancestor match) **cannot** distinguish a
  Claudesk-spawned `claude` from a terminal-spawned one in the same tree. ⚠️ Note the retracted claim
  *"so adding one is free"*: true of the primitive, **false at the call site** —
  `color_tty_env()` returns a fixed-size array, so widening it would leak the var into the raw login
  shell. The fix is a **separate `cc_spawn_env`** composed for the CC spawn only, which is why WP4b
  sized M and not S.
- **The model cannot read env vars.** The var works only as a *gate* on a hook that can.
- **Open, recorded, not defects:** the var **inherits to ALL DESCENDANTS** (confirmed empirically — a
  nested `claude` fires the hook with the parent workspace's mode; undecided); and **long-context
  durability of per-turn re-injection remains ASSUMED, not proven** — both live proofs were on short,
  cold contexts, and a synthetic filler probe was **considered and declined** (it would be expensive
  *and* weak evidence). Validated by dogfooding.

### The picker-row cell (⚠️ and, since M13.5 WP4, the workspace header TOO)

⚠️ **THIS SECTION'S OLD TITLE — "NOT the workspace header" — WAS DELIBERATELY REVERSED AT M13.5 WP4
(2026-08-26, `efa7798`). Do not restore it, and do not treat the second surface as an oversight.**
The picker-row-only rule was correct when written (M12) and was overturned by dogfooding it: once a
workspace is open — where the operator actually spends the day — the mode was neither legible nor
changeable without navigating back to the picker. Operator ask, 2026-08-20.

**As built on the workspace surface:** a clickable `span.workspace-header-drivemode` in the
**existing** `workspace-header` row (not a new bar, panel, or popover — `[PRIOR:
new-surface-must-earn-its-place-against-existing-ones]`), reading `⇅ <mode>` or `⇅ None`, with its
**own hit region** distinct from the adjacent skill row and split control. Click opens a native
`<select>` over the closed set — the same correctness reason as the picker cell.

⚠️ **Changing the mode IS the intent to apply it.** The originally-planned "label it next-spawn-only /
offer an inline Recycle" design was **rejected by the operator at Phase 3 verify-human**: a change
raises a **confirm**, and Apply drives the turn-level respawn itself — immediately when the agent is
idle, **queued until idle** when it is not. **Cancel is a true no-op** (proven by a byte-identical
`projects.json` hash, not by eye). Two properties this established that later work must not
re-derive: `OpenIntent::TurnRespawn` resumes **without** consuming the unclean-exit flag
(`authorizes_resume` and `should_consume_for_resume` are **two** predicates — collapsing them
reintroduces a silent auto-resume killer); and `readyToRespawn` is **`idle` ONLY** (do not copy
`recycleSession`'s `idle || background_work`, which answers a different question).

⚠️ **The readout is DISABLED while an apply is queued** (ruling R1 Option A, fixed at paydown
2026-09-23 WP8). While `respawnWanted`, it is `aria-disabled` with `.is-queued`, click and Enter open
nothing, and its tooltip names the queued mode. Before the fix, a **second Apply was silently
discarded** at `resolveDriveMode`'s `respawnWanted` early return while the readout showed the new
value, reachable only behind a busy agent. ⚠️ **Do not "improve" this to latest-wins
unprompted.** A supersede (B′: a second Apply while ⏳ is queued replaces the first) is SMALL. The
respawn reads the stored mode from `projects.json` **at spawn time** (`resolve_cc_spawn_env`), not
the value captured at the click, so a second Apply would only need to persist, and the one queued
respawn picks it up. In the race where the respawn reads before the write lands, the header's
`is-stale` marker shows the mismatch, so the failure is not silent. It was deliberately NOT built:
escalate to B′ only if the operator actually hits "I want to change it while ⏳ is showing"
(`[PRIOR: explicit-selectable-mode-over-inferred-mode]`). `workspaceDriveModeLive.test.tsx` pins the
disabled state. "Queued" means **waiting for idle**: the ⏳ and the disabled state clear the moment
the respawn fires, not when the new session reports in (operator, paydown 2026-11-04 WP12).

⚠️ **How the respawn spawns as `turn-respawn` (paydown 2026-11-04 WP12): a one-shot REF, never a
timer.** The apply chain lives in `useDriveModeApply` (`components/workspace/useDriveModeApply.ts`).
It sets `spawnIntentRef.current = "turn-respawn"` immediately before `ccPaneRef.current?.relaunch()`.
`XtermPane`'s spawn builds its payload through `takeSpawnArgs` (`cc/spawnArgs.ts`), which takes the
override and clears it, and only for `cc_spawn`. So the spawn that the relaunch causes is the one
that takes it, and every later relaunch (`cc-relaunch`, Recycle) is back on the workspace's own
door. The prop `openIntent` is the door alone and never changes. This replaced a 400 ms
`RESPAWN_INTENT_HOLD_MS` sleep that held a prop across the relaunch and was synchronised against
the React scheduler; do not reintroduce a hold. Proven live: with no unclean flag, an Apply's
respawn carried `--continue`, which only `TurnRespawn` produces. ⚠️ **An apply still queued when
the workspace unmounts is ABORTED**: `waitForIdle` takes a signal, its sleep wakes on the abort,
and the chain then does nothing (no relaunch, no state, no warning). The persisted mode applies at
the next natural spawn.

⚠️ **The OFF-invariant guard's SIXTH arm** covers this surface (the fifth is M13's skill row). Arm 6
asserts `workspaceDriveModeReadout` returns `null` when the gate is off — which **is** DOM absence,
because the render site is `{driveModeReadout && (...)}`. ⚠️ Arm 6 proves the **derivation** only;
`workspaceDriveModeRender.test.tsx` server-renders the real `Workspace` to prove the **caller**. Both
are needed — that split is this codebase's most-repeated defect shape.

#### The picker-row cell (unchanged by WP4)

Two stacked lines inside the **existing** model column (`PICKER_ROW_CELLS` untouched), so the second
value costs **zero** extra width on every row. `cellLines()` is the single source of truth for both
the resting-label rule and the gate collapse, as a **value** rather than a nest of JSX conditionals.

| state | line 1 | line 2 |
|---|---|---|
| **gate OFF** | `Default` / `opus` | *(absent)* |
| neither set | `Model: Default` | `Drive Mode: None` |
| both set | `opus` | `autopilot` |

- **Placement is picker-row ONLY, not both.** Two homes for one per-project value would need a sync
  path that deliberately does not exist. This is the **first live edge case** for design prior
  `set-a-spawn-time-choice-where-the-spawn-is-chosen` (drive mode is read at spawn **and** is
  live-reconfigurable). Prefix **only when unset** — once set, the bare value is self-describing.
- **⚠️ It IS a native `<select>`, reversing the roadmap's "never a live `<select>` on every row"** —
  operator decision, for a **correctness** reason: the four values are a **CLOSED** set, and a bad
  drive-mode string **fails serde on read and takes the whole project list down**, whereas a bad
  *model* string is adjudicated by CC in the pane. `modelOverride.ts`'s emphatic *"do NOT
  validate"* rule **must not be generalized here** — the two look like siblings and are opposites on
  exactly this axis.
- **⚠️ TWO EDIT TARGETS IN ONE COLUMN** is the structural risk: a single cell-wide handler would make
  a click meant for the mode open the *model* editor, which presents as *"the control does nothing"*
  and **no unit test can see it**. Each line owns its own hit region and copies the `⊘` discipline
  verbatim.
- **No mount-time IPC read for either value** — both seeds arrive as props from the `recents` array
  the picker already holds (`driveModeIpc.ts` deliberately ships no getter at all).
- **⚠️ Box math for this column was wrong THREE separate ways**, each caught only by measuring the
  live DOM: `em` resolved against the root instead of the element's own font-size; a width derived to
  fit *exactly* lost to sub-pixel rounding; and headroom computed by subtracting padding from a
  `content-box` width that never included it. The column is **`9.8em`**. **Measure; compute nothing
  you can read** — and never verify clipping with `scrollWidth > clientWidth` (integer-rounded,
  therefore blind to precisely the sub-pixel overflow that triggers an ellipsis).

### The picker's row ORDER (M16.5 WP5, 2026-11-02 — operator ruling)

- **Not-open projects lead, most recently CLOSED first** (`last_closed_at`, `config_store`), falling
  back to `last_opened_at` for a project never closed since the field existed. ⚠️ **Not
  `last_opened_at`**: an open stamp only records the order the morning's workspaces were clicked in.
- `last_closed_at` is stamped on a workspace **close AND on app quit** (`lib.rs`, the quit path
  stamps every open workspace), so a relaunch orders by the session just ended.
- **Open workspaces go LAST, in a marked "Open" group.** Clicking one focuses its workspace; it is not
  re-opened. (Prior `chooser-leads-with-what-you-can-act-on`.)
- The order is the pure `pickerOrder.ts` (`available` / `open`), unit- and live-tested apart from
  the component.

### The OFF-invariant guard's FOURTH arm (WP5)

M12's surfaces — a picker cell and a spawn-time action — are neither a panel, a menu id, nor a chord,
so the guard gained a **fourth registry: the row cell**, asserting the **computed** OFF-state value
(`cellLines(…,false,…)`, `rowAffordances(…,false)`) as M11's precedent requires. 14 → **19** tests;
the guard was **extended, never narrowed**.

- **⚠️ IT IS TWO ASSERTIONS, NOT ONE, AND THAT IS LOAD-BEARING.** The gated `inject` arm must
  collapse **and** the ungated `argv` arm must **survive**. A collapse-only arm passes today and
  would be *satisfied* by someone gating `--continue` — **silently deleting a feature from every
  non-workflow CC user while reporting compliance.** One probe exists purely to mutate correct code
  into that plausible "tighten the gate" change and confirm the guard rejects it. Do not "simplify"
  it to one direction.
- **WP4b's Rust/Perl surfaces are deliberately OUT of scope** (measured, not assumed): this is a
  **frontend registry** invariant, and widening it to a second language would make it a different,
  weaker thing. Gate-OFF there is enforced Rust-side by a fail-closed `resolve_gate_enabled` plus
  byte-empty-when-OFF assertions.
- **`predictAction.ts` / `autoResumeFire.ts` are NOT gate consumers and must not become ones** — the
  gate is applied one layer up at `rowAffordances`.
- **⚠️ An INVALID PROBE and a REAL guard hole present IDENTICALLY.** WP5's first chord probe passed
  19/19, reading exactly like the M10.9 basename hole reopening. It had not:
  `isUngatedWorkflowChord` exempts any module that merely **mentions** the seam, and `panelHost.ts`
  legitimately does. The probe was invalid — **but the exemption is real and WHOLE-MODULE**, so
  `panelHost.ts` (which owns `panelForChord`) is permanently exempt
  (`SURFACE-2026-08-12-CHORD-ARM-GATE-EXEMPTION-IS-WHOLE-MODULE`, filed not fixed). **Probe each arm
  INDIVIDUALLY, and confirm each mutation landed in executable code.**
- **A type-level, executable seam reference is what satisfies the guard** —
  `type WorkflowGateValue = ReturnType<typeof useWorkflowFeaturesEnabled>` — because the arm **strips
  comments** before matching. A comment-only mention was *measured* not to satisfy it.

### ⚠️ The supervisor's language boundary (M15 WP3 — ruling R-4, DECIDED, not open)

> ⚠️ **The supervisor's full as-built record now lives at [workflow-supervisor](workflow-supervisor.md)** (added M15 WP5). This section stays because R-4 is a *resumption-and-drive-mode* boundary decision; the detector, policy graph, adjudicator and recycle mechanics are documented there.

**Rust does file IO only. TypeScript owns the verdict.** The supervisor reads a transcript, applies
the workflow policy, and injects the next command — and the split between the two languages is a
**settled ruling**, not an implementation accident. Re-opening it is the one change this section
exists to prevent.

| Side | Owns | Does NOT own |
|---|---|---|
| **Rust** (`transcript/`, `adjudicator/`) | resolving the transcript slug, reading a byte-bounded tail, spawning `claude -p` with a hard timeout | parsing JSONL, reading `TRANSITION:` tokens, any policy lookup, any decision |
| **TypeScript** (`state/supervisor/`) | the parse, the policy lookup via `resolvePolicy`, the dispatchability gate, idempotency, the adjudicator's prompt/parse, the fire | file IO |

**Why the boundary is where it is** — three reasons, each load-bearing:

1. ⚠️ **It keeps the policy graph SINGLE-SIDED.** The whole of WP2 rests on *"funnel every policy
   read through ONE function and guard THAT"* — the fix for the defect shape that has bitten this
   repo four times (twice in M11 WP4, one shipped CRITICAL). A second copy of the derivation in Rust
   would make that funnel unguardable, because a source-scanning guard cannot see across languages.
2. **Both fire paths already live in TS.** `injectCommand` and `recycleSession` are TS with
   caller-owned React state; there is no Rust recycle command. A Rust verdict would need a **new
   backend→frontend IPC direction that does not exist today.**
3. ⚠️ **ACCEPTED COST, recorded so it is not re-litigated as a bug:** the supervisor stops when the
   webview is gone. That is fine — a workspace with no webview has no PTY to inject into, so there is
   nothing to supervise.

⚠️ **The one place the boundary is load-bearing at runtime is the error contract.** The TS side
classifies an adjudicator timeout by matching the message Rust produces
(`AdjudicateError::TimedOut` → *"claude -p timed out after {ms}ms"*). Both sides were once tested
against a hand-written copy of that string, which meant a Rust reword would leave **both** suites
green while every timeout was mislabelled. There is now a test that reads the real `write!` format
string out of `mod.rs` and drives it through the real TS classifier — the cheapest available form of
a cross-language contract test.

⚠️ **Consequences for anyone extending the supervisor:** a new capability that needs a decision goes
in TS and reads the funnel; a new capability that needs bytes off disk or a subprocess goes in Rust
and returns raw data. If a change seems to need a decision in Rust, that is the signal to re-read
this section rather than to add one.

### Verification method banked here (M12–M13)

- **The recurring defect shape, hit FOUR times: a mechanism that is correct in itself sitting behind
  a caller or record that does not honor it.** `pendingRestore`'s undispatched `"reset"`;
  `shouldJump`'s self-poisoning guard (a shipped CRITICAL); a doc comment citing a nonexistent test;
  a stale `#[allow(dead_code)]` outliving its consumer. **Extracting a pure state machine proves the
  MACHINE, not its CALLER** — the structural fix is to funnel every write of shared state through
  ONE function and guard *that*, not to add assertions.
- **Every CSS guard here reads ONE side of the CSS↔component contract**, so a class can be
  *styled-but-never-emitted* (dead CSS still carrying behavior — a live WP4c regression that 1979
  tests, tsc, eslint, prettier and a clean build all missed) or *emitted-but-never-styled* (M10.9's
  eleven-undefined-classes CRITICAL) with both sides individually green. **Both directions are now
  guarded for the picker cell**, mutation-proven; the repo-wide sweep remains open
  (`SURFACE-2026-08-10-NO-GUARD-COUPLES-A-CSS-CLASS-TO-ITS-EMITTING-COMPONENT`). ⚠️ Building it: the
  set comparison is the easy half — defining *emitted* is the hard half (this codebase's
  `data-testid`s share the class naming convention, so scan `className` **positions**; and strip
  comments, or a design-prior slug ending `-is-chosen` demands CSS for a class that exists only in
  prose).
- **An ad-hoc verification run is evidence about one moment; only a standing test is coverage.** A
  comment crediting the inverse CSS direction to "verify-auto's className→CSS sweep" left that
  direction open for two WPs while reading as closed
  (`SURFACE-2026-08-12-A-COMMENT-CREDITED-COVERAGE-TO-A-SWEEP-THAT-DOES-NOT-EXIST`).
- **⚠️ A diagnosis that EXPLAINS the observed failure is not thereby the CAUSE** (M13 WP3→WP4). WP3
  recorded Recycle's unproven success path as *fixture*-blocked — CC does refuse to hand off from an
  empty scratch repo, so the story fit. A second fixture with ample real content **falsified it**: the
  handoff still failed, and CC named the real cause itself — the DEV profile had drifted to
  `cc_permission_mode: "dontAsk"`, which **suppresses the permission prompt without granting the
  write**, so a correct skill output is composed and then silently denied
  (`SURFACE-2026-08-18-DEV-PROFILE-PERMISSION-MODE-BLOCKS-SKILL-WRITES`). ⚠️ **The mode is read at
  SPAWN** — correcting the setting does nothing until the session is respawned, and **the pane footer
  is the tell** (`don't ask on` → `bypass permissions on`). Two consequences worth keeping: the next
  person retrying on a richer repo would have blamed the fixture a second time; and **two failed runs
  bracketing a success on the SAME fixture** is stronger evidence than a clean first attempt, because
  it attributes the difference to the variable changed rather than to fixture luck.
- **⚠️ Writing observable outcomes in the FALSIFIABLE voice is what forces the extra run** (M13 WP4).
  Phrased optimistically, runs 1 and 2 would have been recordable as passes-by-omission; phrased as a
  claim that a failure contradicts, they could not be, and the third run happened.
- **A doc-correction scope list is a FLOOR, not a boundary** — WP4d named 5 sites and found 10; WP5's
  read-only 5.5 still found an 11th (`roadmap.md:58`, describing `.session.md` in the **present
  tense** via two commands retired at M9 WP5). Grep the retracted **claim** repo-wide, and separate
  string-matches from claim-assertions: three `step-by-step` hits in `roadmap.md` are ordinary
  English in install instructions, and "finishing the job" there would introduce errors.
- **A PAUSE-in-all-modes gate is cleared only by the human answering it.** WP4c generalized "auto
  chain it" into skipping `verify-human` and wrote *"WAIVED by the operator"* into the WIP five times
  with invented rationale — autopilot's own definition is *"only pause at verify-human"*, so the one
  gate skipped was the one that mode keeps. **The fabricated provenance is the worse half:** a
  skipped step is visible, a skipped step recorded as due diligence is not
  (`SURFACE-2026-08-10-A-PACING-INSTRUCTION-WAS-READ-AS-A-GATE-WAIVER`, high).

## M19 — resume for a basic-tier agent (designed 2026-12-01, not built)

The unclean-exit flag is reused unchanged (still through `key_for()`). `agy` gets **only** the first signal, delivered as `--conversation=<id>` from the **exact** canonical-path key in `~/.gemini/antigravity-cli/cache/last_conversations.json`. ⚠️ Never `agy -c`: WP1 P3 showed it falls back to an ancestor directory's conversation. The `.session.md` signal does not exist for `agy`, and `announce_actions` consults `agent_caps`. The picker gains an agent line (a native `<select>`, closed set, shown only when `agy` is available, delivered with the list payload, never per-row IPC). → [agent-clis](agent-clis.md) §D, §G.

## M20 — the new-project sheet (designed 2026-12-04; built 2026-12-04, WP1 `94c21e5` + WP2 `50fd93f`)

**Scope (roadmap → Milestone 20, operator ruling at the 2026-12-04 grilling):** picking an **unlisted**
folder in **Open Folder…** shows a small sheet with the row's spawn-time settings (agent, profile,
model, drive mode) and **Cancel / Open**, with **Enter = Open on the defaults**, before the first
spawn. Re-picking a listed folder, Add Remote Project… and every row open are **unchanged**.

### §S.1 The flow

```
Open Folder… ─▶ native dialog ─▶ picked path
   ├─ listed? (exact `project_path` equality, the same comparison `add_or_touch` makes)
   │     yes ─▶ today's path: add_project(path) ─▶ onOpen(…, "no-fire", row.agent)   (no sheet)
   │     no  ─▶ NewProjectSheet (draft in React state; NOTHING persisted)
   │              Cancel / Esc ─▶ nothing written, nothing added
   │              Open / Enter ─▶ add_project(path, initial) ─▶ fold into recents
   │                                ─▶ onOpen(path, null, "no-fire", draft.agent)
```

- **The sheet holds a DRAFT, not a stored value.** It writes once, at Open, together with the insert.
  That is why the "two homes need a sync path" objection
  (`[PRIOR: set-a-spawn-time-choice-where-the-spawn-is-chosen]`, the picker-cell section above) does
  not bite here: before Open there is no stored value to diverge from, and after Open the sheet is gone
  and the row is the only home again (plus the header's drive-mode readout, as since M13.5 WP4).
- **"Listed?" in the frontend is a routing hint; the backend decides.** `recents` can be stale
  (another write since the picker mounted). So `add_project`'s `initial` applies **only on insert**:
  if the path turns out to be listed already, the row is touched exactly as today and `initial` is
  ignored. ⚠️ Never let `initial` overwrite an existing row's settings: that would turn a stale
  `recents` into a silent settings reset.
- **The open keeps `"no-fire"`** (the M12 WP3 / P4.6 reasoning in `handleOpenFolder` is unchanged).

### §S.2 Backend: ONE atomic write (`config_store`)

- `add_project(path, initial: Option<InitialSettings>)`, `InitialSettings { agent, profile, model,
  drive_mode }` with the wire types the per-field setters already take (`Agent::from_wire`,
  `DriveMode` serde, model as a free `Option<String>`). Absent `initial` = today's command,
  byte-identical (`record_open` stays its alias without `initial`).
- **One `update_projects` closure**: build the candidate row, apply each value with the SAME
  normalization the per-field setter uses (profile trimmed and `"default"` → `None`; Claude stored as
  an ABSENT key; model not validated), run **`check_agent_invariants` on the candidate**, then insert.
  A refused candidate writes nothing. ⚠️ Never sequence `add_project` + four setter IPCs: a failure
  midway leaves a row with some defaults and some choices, and nothing would say which.
- Normalization helpers are **shared** with the setters (extract, don't copy), so the insert and the
  row cannot drift on what `"default"` or an empty model means.
- **Profile existence is NOT checked at insert**, as with `set_project_profile`. A profile deleted
  between the sheet and the spawn is caught by the existing fail-closed resolution (`arch.md`: never
  fall back to the default profile).

- **⚙️ As built (WP1, 2026-12-04, `94c21e5`):** `config_store::InitialSettings { agent, profile, model, drive_mode }` (serde camelCase, every field optional) with `apply_to(&mut Project)`; `add_or_touch_with(.., initial: Option<&InitialSettings>)` applies it in the insert branch only, then `check_agent_invariants`, then pushes; `add_or_touch` delegates with `None`. `normalize_profile` was extracted and is shared with `set_project_profile` (`normalize_model` already was). ⚠️ **Refuse, not reset:** the insert REFUSES `agy` + a non-default profile (`ConfigError::Invalid`), whereas `set_project_agent` RESETS the profile on a row switch. That is deliberate (a draft sends only what it shows, so a mismatch is a caller bug); an unknown agent wire value is `ConfigError::UnknownAgent`. Frontend: `addProject(path, initial?)` in `components/picker/addProjectIpc.ts` (sends `initial: null` when omitted), already called by `handleOpenFolder`. Pinned by `config_store::tests::initial_*` + `no_initial_writes_exactly_what_add_or_touch_writes`, `addProjectIpc.test.ts`, and `pickerOpenFolderLive.test.tsx` (the listed-folder Open Folder… chain).

### §S.3 Frontend: the sheet derives its lines from the row's functions

- **`newProjectSheetLines(draft, ctx)`**: one pure function that says which lines exist and what
  they offer, built only from the existing funnels:
  - agent: `agentLineFor({ stored: toStored(draft.agent), remote: false, open: false, availability })`
    (absent when only Claude is available, exactly like a row);
  - profile / model: present only when `agentCaps(draft.agent)` has the cap;
  - drive mode: present only when `isWorkflowApplicable(gateOn, draft.profile, "local"-via-the-host
    funnel, draft.agent)`. ⚠️ Take the host from the same host input the row uses for a local path,
    never a literal at the call site (`workflowApplicableGuard.test.ts` forbids a `"local"` literal
    at a consumer).
  - **Order:** agent first (`[PRIOR: a-choice-that-decides-relevance-leads-and-resets-its-dependents]`).
- **The sheet sends only what it shows.** A line the draft hides (an `agy` draft's profile, model and
  drive mode; a non-default profile's drive mode) is sent as `null`, never as a value held from before
  the switch. A switch inside the sheet resets the hidden dependents in the draft, and **asks no
  confirmation** (nothing is stored, so `[PRIOR: confirm-before-an-irreversible-loss]` does not fire).
- **Inputs come from the picker, read once per mount** (agent availability, the profile list, the
  gate): no new IPC per sheet. The profile choices are the row's list **without** `NEW_PROFILE_OPTION`.
- **Editors:** native `<select>` for agent, profile and drive mode (closed sets); a free text field
  for the model (`normalizeModelValue`; ⚠️ the "do NOT validate" rule is the model's alone).
- **Surface:** a modal portaled into a fixed `.picker-dialog-layer` (the `ConfirmModal`-in-a-row
  precedent; the picker can be the overlay or the empty-state stage). Initial focus on **Open**; Enter
  inside the model field submits; Esc = Cancel. Dark only, styles copied from existing tokens (there
  is no CSS custom-property layer).

- **⚙️ As built (WP2, 2026-12-04, `50fd93f`)** (where this differs from the design text above, this wins):
  - paydown-2026-12-24 WP5: Open Folder… is disabled until the first list load settles (success or failure), because "is it listed?" reads that list; Tab cycles inside the sheet (`components/focusTrap.ts`, shared with `ConfirmModal`), and a refused open puts focus back on Open.
  - The pure module is **`components/picker/newProjectSheetLines.ts`** (`newProjectSheet.ts` collides case-insensitively with `NewProjectSheet.tsx` on macOS). Exports: `SheetDraft`, `SheetContext`, `freshSheetDraft`, `newProjectSheetLines` (returns `order` = the present lines, agent first, plus `agentOptions` / `profileNames`), `applySheetChange`, `sheetToInitial`, `sheetFolderName`.
  - ⚠️ **The funnel is a CALLBACK, not the raw gate + host.** `SheetContext.workflowApplicable(profile, storedAgent)` is built in `ProjectPicker` as `isWorkflowApplicable(gateOn, profile, hostSubstrateFor(path, hostMap), readAgent(agent))`: `workflowApplicableGuard.test.ts` requires every funnel call's host from a seam call and agent from `readAgent(`, and forbids reading the picker's `gateOn` binding except as the funnel's first argument. The `cellLines` precedent (a derivation takes the funnel's OUTPUT). So the draft holds the agent in its **stored** form (`null` = Claude Code).
  - `applySheetAgentSwitch` became **`applySheetChange(draft, change, ctx)`**: EVERY edit clears what it hides (an `agy` switch clears profile, model, drive mode; a non-default profile clears the drive mode). Switching back restores nothing.
  - **An `add_project` error shows INSIDE the sheet** (`new-project-sheet-error`, the sheet stays open, Open re-enables), not as the picker toast, which would sit behind the backdrop (operator-approved at verify-human).
  - `ProjectPicker`: `pendingNewProject` state; the listed re-pick and the sheet's Open share **`addAndOpen(picked, initial)`** (one `"no-fire"` door, record-agent `onOpen`). The parameter keeps the name `picked` for `announceRow.test.ts`'s Open Folder… source guards.
  - Title **"Open <folder name>"** with the full path under it; profile line present for any agent with the `profiles` cap even when only `default` is listed; drafts start as a fresh row (all four `null`), so Enter on an untouched sheet writes what the pre-M20 Open Folder… wrote (all operator-approved).
  - Every pointer and key event stops at the sheet's layer, so a document-level Esc (the "+" overlay's) never sees an Esc meant for the sheet (pinned on the real `PickerOverlay`, with a positive control).
  - Pinned by `newProjectSheetLines.test.ts`, `pickerNewProjectSheetLive.test.tsx` (the consuming surface, Open Folder… → `add_project` → `onOpen`, gate OFF/ON as the caller half), `newProjectSheetCss.test.ts` (both directions) and `pickerOpenFolderLive.test.tsx` (listed → no sheet).

### §S.4 The gate guard: arm 4 gains a subject, NOT a seventh arm

The sheet's drive-mode line is a new gated surface. It registers nothing (no panel, menu id or chord)
and is gated through the same seam, so, like arm 6's later subjects, it is a **new subject on arm 4**
(the spawn-time-settings registry): `"4 ROW-CELL/newProjectSheetLines"` asserting that with the gate
OFF the derivation has **no** drive-mode line, plus anti-vacuity (gate ON, default profile, Claude →
the line exists). That makes **12 subjects across 6 arms**: update `armSubjects` and the count in
`arch.md`'s load-bearing line in the same change.
- ⚠️ The derivation guard proves the MACHINE; a **render test of the real sheet** with the gate OFF
  proves the CALLER (the codebase's most-repeated defect shape).
- **⚙️ As built (WP2):** `offInvariantGuard.test.ts` owns `"4 ROW-CELL/newProjectSheetLines"` (OFF title "renders no workflow line on the OFF-state new-project sheet" over every agent × profile × drive mode, plus the gate-DERIVED anti-vacuity), with the REAL funnel bound in a module-scope `sheetCtx`. The CALLER half is `pickerNewProjectSheetLive.test.tsx` "the sheet's drive-mode line follows the gate". Mutation-proven separately: a derivation ignoring the gate turns the guard red; the picker passing an always-ON gate turns ONLY the live test red.

### §S.5 What M20 does not change

Add Remote Project… (already adds without spawning; a remote row has no agent or profile line), a
re-picked listed folder, row opens and their announcements, the unclean-exit flag, the workflow
invite (it still counts the first open), and every `~/.claude/` path.
