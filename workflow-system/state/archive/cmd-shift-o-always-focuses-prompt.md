---
workflow: task
state: close (complete)
completed: 2026-12-15
created: 2026-12-15
docs-only: false
---

# Task: ⌘⇧O always focuses the Prompt editor

**Workflow:** task
**State:** Completed 2026-12-15
**Created:** 2026-12-15
**Source:** inbox `2026-12-15-claudesk-companion-cmd-shift-o-always-focuses-prompt.md` (claudesk-companion, feature-request)

## Problem Statement
⌘⇧O focuses the Prompt editor only when the Prompt panel *becomes* front; when it is already front (e.g. right after an agent key focused the CC pane) the focus stays put and typed text lands in Claude Code's input line.

## Context
- `src/components/workspace/RightPanelHost.tsx` — capture-phase keydown router; the `panelForChord` arm calls `setPanel(selectPanel(...))` and nothing else.
- `src/components/workspace/prompt/PromptPanel.tsx` — `autoFocus={visible && panelFront}` on `@uiw/react-codemirror`; `useCodeMirror` focuses only on a false→true change of `autoFocus`, so an already-front panel never refocuses.
- `src/components/workspace/panelHost.ts` — `panelForChord` (`"o"` → `"prompt"`), `selectPanel`.
- `src/components/workspace/chordRegistry.ts` — `panel-select-prompt` entry (outcome "Show the Prompt panel"; rendered in Settings' hotkey list).
- `src/components/workspace/editor/EditorPanel.tsx` — precedent for capturing the live `EditorView` via `onCreateEditor`.
- Remote workspaces: the Prompt panel is present (`workspaceSurfaces.ts` REMOTE), and the chord arm reaches `setPanel` for `"prompt"` unconditionally, so one fix covers both.

## Design
- **Host → panel focus request as a counter prop** (`focusRequest: number`), bumped by the ⌘⇧O arm only. Not a registered callback: when the panel is NOT yet front its slot is `display:none` at keydown time, so a synchronous `view.focus()` would hit a hidden element. A prop change is read by an effect that runs **after the commit** that makes the slot visible, so both cases (already front / becoming front) go through one path.
- **PromptPanel effect** on `[focusRequest, view]`: if `focusRequest > 0 && visible && panelFront`, then `view.focus()` and move the caret to `doc.length` (`scrollIntoView: true`). Keying on `view` covers the lazy first mount (the chord can arrive before the `lazy()` chunk loads).
- **Caret: end of draft** (as requested; the companion appends dictated text).
- **Unchanged:** `autoFocus` stays for the tab-click path; no send, no new chord, ⌘↵/⇧⌘↵ untouched. Only ⌘⇧O bumps the counter (tab clicks and the other panel chords do not).
- Registry outcome text → "Show the Prompt panel and focus its editor" (Settings shows it; keep it truthful).

## Work Tree

- [x] T1 `PromptPanel`: add `focusRequest?: number` prop; capture the view via `onCreateEditor`; effect focuses + puts the caret at the end when `focusRequest > 0 && visible && panelFront`
- [x] T2 `RightPanelHost`: `promptFocusRequest` state; the ⌘⇧O arm (`target === "prompt"`) bumps it alongside `setPanel`; pass it to `<PromptPanel>`
- [x] T3 `chordRegistry.ts`: update the `panel-select-prompt` outcome description (+ any test pinning the text)
- [x] T4 Tests: a host-level render test over the real panel (already-front local + remote, becoming-front, editor already focused, no replay on a later tab click, other chords do not focus), mutation-proven per guard. ⚙️ As built: the planned panel-only "not visible → nothing" case was NOT written as its own test; the host only listens while `visible`, and the panel guard is one condition (noted, not claimed)
- [x] T5 `pnpm verify:auto` green
- [x] T6 Live check in `pnpm tauri:dev` via the tauri bridge: Prompt front + CC pane focused → dispatch ⌘⇧O → `document.activeElement` inside `.right-panel-slot--prompt .cm-content`, caret at end; also from another panel

## Evidence (act)
- **T4:** `src/components/workspace/__tests__/promptFocusChordLive.test.tsx` — 5 tests over the REAL `RightPanelHost` + `PromptPanel` (remote already-front; local becoming-front then already-front; editor already focused; no replay on a later tab click; ⌘⇧D does not focus). Draft seeded non-empty so caret-at-end discriminates. Mutation-proven one at a time (cp-aside + shasum restore): no host bump → 4 fail; no caret move → 4 fail; no one-shot guard → 1 fails (the replay test); no `view.focus()` → 2 fail.
- **T5:** `pnpm verify:auto` EXIT=0 (135s; 347 files / 4429 vitest tests; cargo 1656 lib tests).
- **T6:** dev build (agent-launched PID 62123, stopped after), scratch-c, via the tauri bridge: start focus CC pane → ⌘⇧O → PROMPT (becoming front); seeded a 28-char draft with caret 0, refocused CC pane with Prompt front → ⌘⇧O → PROMPT, caret 28/28. Probe draft cleared after. Remote live NOT run (jsdom covers remote; same code path, `target === "prompt"` arm has no surface check); the companion's installed-app probe is the remote/prod check.

## Follow-up after close (not task scope)
- ✅ DONE 2026-12-16: released as v0.11.3 (tag `v0.11.3`, release commit `a70243e`, tap `874f293`); replied to the companion inbox (`2026-12-16-claudesk-cmd-shift-o-focus-shipped-v0.11.3.md`). Was: `/release` (the companion drives the installed prod app), then reply to `/Users/stayman/Personal/projects/claudesk-companion/workflow-system/inbox/` with the version + commit.

## Verification Observable

**Observable:** With the Prompt panel ALREADY front and the keyboard focus in the CC pane, ⌘⇧O moves the focus into the Prompt editor with the caret at the end of the draft (local and remote), without replaying on a later tab click.
**Verification command:** (1) live, dev build via the tauri bridge: focus the CC pane's `.xterm-helper-textarea` → dispatch ⌘⇧O on `document` → read `document.activeElement` + the CM6 selection; (2) `./node_modules/.bin/vitest run src/components/workspace/__tests__/promptFocusChordLive.test.tsx src/components/workspace/__tests__/chordRegistry.test.ts`
**Expected result:** (1) `afterO2: "PROMPT"` with `head === len` for a non-empty draft whose caret was set to 0; (2) all tests pass.

## Verification Result

**Status:** PASS
**Date:** 2026-12-15
**Evidence:** (1) live (dev build PID 62123 launched 20:12:42, source mtimes 20:09 so it ran this code): `{"start":"CC","afterO1":"PROMPT","beforeO2":"CC","promptFront":"true","afterO2":"PROMPT","head":28,"len":28}`. (2) `Test Files  2 passed (2)` / `Tests  27 passed (27)`.
**Notes:** The failing case from the inbox (already front, focus in the CC pane) now lands in the Prompt editor at end-of-draft. Remote was checked under jsdom over the real host only; the installed-prod + remote check is the companion's own probe after the release.

## Current Node
- **Path:** Task > verify (complete)
- **Active scope:** all complete, ready for close
- **Blocked:** none
- **Open discoveries:** none

## Retrospect
- **What changed in our understanding:** the first design (focus effect keyed on `[focusRequest, view, visible, panelFront]`) would have REPLAYED an old ⌘⇧O on any later tab click or workspace switch, moving the caret to the end unasked. A one-shot `handledRef` fixes it, and a dedicated test (mutant: 1 fail) pins it.
- **Assumptions that held:** the inbox diagnosis (`autoFocus` fires only on a false → true change) was exact; one fix covers remote, because the chord's `"prompt"` arm has no surface check; jsdom can focus CM6's `contentDOM` and read the selection, so a real-host render test was enough without a new harness.
- **Assumptions that were wrong:** none on the problem. The plan's panel-only "not visible" test was not written (noted on T4).
- **Approach delta:** a counter prop instead of a registered callback (as planned); `view` is held in state so the lazy first mount still honours a request that arrived early.

## Closure notice
> **Closure notice:** ⌘⇧O now always puts the keyboard focus in the Prompt editor with the caret at the end of the draft, even when the Prompt panel is already front, in local and remote workspaces. It reaches the installed app with the next `/release`; the companion is told the version then. Requester = the companion workspace (operator-run): the reply goes to its inbox after the release.

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->
