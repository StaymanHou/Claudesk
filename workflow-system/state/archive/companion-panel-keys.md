---
drive_mode: autopilot
---

# Feature: Companion link, panel-aware keys (`key_panel`)

**Workflow:** feature
**State:** Completed (2026-12-26)
**Created:** 2026-12-26

## Problem Statement
The phone's keys land where the operator doesn't expect: after a dictated prompt is sent they still go to the Prompt, and the Prompt tab appears only once the first words arrive. The phone also cannot see which right tab is in front, so it offers keys that do nothing. This is Part A of `workflow-system/inbox/archive/2026-12-26-claudesk-companion-panel-keys-and-projects.md`: five additions to protocol v1, all ignored by a peer without them. Part B (projects from the phone) is out of scope: `SURFACE-2026-12-26-COMPANION-PROJECTS-FROM-THE-PHONE`.

No third-party dependency. As-built authority: `workflow-system/product/arch/companion-link.md` §E and §F.

## Design decisions
- **`hello.features`** = `["key_panel"]`, always sent.
- **`show_prompt`** is listed for every workspace (every workspace has a Prompt tab) and handled by the right half, like `show_docs`: `showPanel("prompt")` + `noteFocus(id, "prompt")`. It fronts the tab on a background workspace too. No promotion, no window activation, no text.
- **`keys.panel`** absent → today's focus-record rule. `left` → `terminalKeys`; `right` → `promptKeys`, refused with `surface_absent` unless the Prompt is the front tab. It never writes the focus record. Any other value → `bad_request`, in Rust.
- **`focus.right_tab`** is the panel actually rendered (`panel`, after the gate and surfaces are applied, not `storedPanel`), written by `RightPanelHost` to the companion store; omitted when there is no center stage, as `workspace_id` is. `other` is reserved: today's five tabs all have names.
- **After a successful `send_prompt`**: record → `terminal`; real focus too, only at center stage. ⚠️ Real focus moves only when it is inside that workspace or on `<body>`: a send must not pull the keyboard out of an open picker, Settings or the Phone sheet. A refused send moves nothing.
- ⚠️ The front-tab ref that `keys {panel:"right"}` reads must be current by the time the `show_prompt` reply goes out (the phone may send keys next), so it is written in a layout effect, not a passive one.
- Standing rules kept: the key target is never read from `document.activeElement`; no `requestAnimationFrame`; no request text in logs; the exact text "Nothing to scroll in that direction." is untouched.

## Work Tree

- [x] Phase 1: panel-aware keys, `show_prompt`, `right_tab`, focus after send
  **Observable outcomes:**
  - CLI: `cargo test companion_link` exits 0, covering: `hello` line contains `"features":["key_panel"]`; `keys` with `panel` left/right parses and reaches the webview with it, without `panel` the forwarded object has no `panel` key, `"panel":"up"` → `bad_request`; `show_prompt` is routed and never activates the window
  - Browser (dev app over the MCP bridge, state-changing: scratch workspaces' drafts and sessions): `run_command show_prompt` on a scratch workspace with Docs or Editor in front → reply ok, Prompt tab `aria-selected=true`, draft text unchanged, center stage and front app unchanged; same on a background workspace
  - Browser: record on `prompt`, `keys {panel:"left"}` → the token appears in the CC terminal buffer and not in the draft; record on `terminal` with the Prompt in front, `keys {panel:"right"}` → the token appears in the draft and not in the terminal
  - Browser: another right tab in front, `keys {panel:"right"}` → `surface_absent`, draft unchanged; the published `focus.right_tab` names that tab and changes on each tab switch
  - Browser: after an ok `send_prompt`, plain `keys` reach the terminal and at center stage real focus is in the CC pane; after a refused one (empty draft) plain `keys` still reach the Prompt
  - Browser: `send_prompt` at center stage with the ⌘⇧N picker open → the picker's filter keeps real focus
  - CLI: `pnpm verify:auto` exits 0
  **Alignment questions:**
  - Dictate on the phone, send, then use the phone's keys: do they now land where you expect?
  - (decision) A phone Send moves the Mac's keyboard focus to the Claude Code terminal even if you were typing in that workspace's Editor. The request asks for this; still what you want?
  - (decision) A phone Send leaves focus alone while the picker, Settings or the Phone sheet is open. Right?
  - [x] P1.1 Rust: `features` on `hello`; optional `panel` on `keys` (rename `ScrollPanel` → `Panel`, shared); `ShowPrompt`; tests
  - [x] P1.2 Webview store and publisher: `show_prompt` command, front right tab per workspace, `right_tab` in `focus`
  - [x] P1.3 `linkBridge.ts` routing: `keys.panel`, `show_prompt`, focus back to the terminal after a sent prompt
  - [x] P1.4 `RightPanelHost` / `Workspace` handles: `showPrompt`, the front-tab check, the guarded real-focus move, reporting the rendered tab
  - [x] P1.5 Tests through the real panel and real Workspace, each mutation-proved
  - [x] P1.6 Stand-in client (`show_prompt`, `keys --panel`, prints `features`) and arch §E/§F
  **Build notes:** the front tab lives in the companion store (`rightTab`), one value for `focus.right_tab` and for the `keys {panel:"right"}` refusal. `frontPrompt` uses `flushSync`, so `show_prompt` answers only once the tab is in front. 15 mutants, all killed; "steal focus from outside the workspace" first survived (the picker is itself a dialog) and got its own input.
  - [x] verify-auto
  - [x] verify-self (driven by the orchestrator: the `tauri` bridge is not exposed to subagents. Dev app, scratch-b in the background + scratch-c at center stage, every request over the real TLS link from the stand-in phone; the dev `link.json` was swapped and restored, same shasum)
    - [x] `hello` — evidence: `features ['key_panel']`; both workspaces list `show_prompt`
    - [x] `show_prompt` — evidence: Docs → Prompt in front, record `prompt`, draft empty; background scratch-b Editor → Prompt with center stage unmoved; `claudesk_active` stayed false
    - [x] named keys — evidence: `show_prompt` then `keys right` with no wait between → `R1` in the draft; `keys left` → `L1` in the CC input, draft unchanged
    - [x] refusals — evidence: Docs in front, `keys right` → `surface_absent`; `panel: "up"` → `bad_request`; nothing typed
    - [x] `right_tab` — evidence: `docs` → `prompt` → `docs` → `prompt` across the tab changes
    - [x] after a sent prompt — evidence: `UserPromptSubmit` in `status-channel.log`, focus in the CC pane, plain `Z` in the CC input; after a refused empty send, plain `Q` went to the Prompt (it was the text of the next send)
    - [x] picker open — evidence: `send_prompt` ok, focus still in the picker's filter
    - [x] full gate — evidence: `pnpm verify:auto` EXIT 0
  - [x] verify-human
    - [x] P1.verify-human.1 happy path: dictate and Send on the phone, then its keys go to Claude Code (operator: good, 2026-12-26)
    - [x] P1.verify-human.2 (decision) Send takes Mac focus to the terminal even from the Editor (operator: keep)
    - [x] P1.verify-human.3 (decision) Send leaves focus alone while the picker, Settings or another dialog is open (operator: keep, 2026-12-26; the companion session agrees, and wants `focus.panel` to keep reading `picker` while it is open)
  - [x] verify-codify
    Test scope: full — last phase (webview lane EXIT 0, 4646 tests; Rust lane EXIT 0, 1854 lib + integration). No test added here: every approved behaviour already has one that a mutant proved, incl. the consuming surface (`companion-request` through the real App and the real right panel; the TLS leg in `controller.rs`).

**At ship:** reply to `/Users/stayman/Personal/projects/claudesk-companion/workflow-system/inbox/` (one file, no commit there): which build has Part A; background `deliver_text` still does not front the Prompt, so `keys {panel:"right"}` needs `show_prompt` first; Part B is backlogged and gets its own reply on trust detection.

## Code-Quality Review — companion-panel-keys (2026-12-26, on `c590cf8`)

0 CRITICAL, 1 MAJOR, 3 MINOR. All four were fixed the same day instead of backlogged: the MAJOR broke a rule the operator had approved at verify-human.3.

- **MAJOR, fixed:** `show_prompt` and `deliver_text` focused the Prompt with no check, so they took the keyboard out of an open picker, and the guarded Send then moved it to the terminal. The rule held only for a Send on its own. Now all three ask one question, `mayTakeFocus`; without it the tab is fronted and no focus moves (`quietFrontRef`; the Prompt's focus-on-front is our own effect, since CodeMirror's `autoFocus` cannot skip one switch).
- **MINOR, fixed:** arch §E delta 2 still said `commands` can be `[]`; `show_docs` could answer before the tab changed (now `flushSync`, like `show_prompt`); `linkBridge.ts`'s header said "no real-focus reads".
- **Evidence:** 10 mutants, all killed (one first survived and its test was tightened); full gate again, both lanes EXIT 0 (4650 webview tests); live on the dev app through `companion-request` events: with the picker open, `show_prompt` → `deliver_text` → `send_prompt` kept focus in the picker and the prompt was sent; with none open, focus went Prompt → terminal; a tab click on Prompt still focuses it.

## Current Node
- **Path:** Feature > finalize
- **Active scope:** none
- **Blocked:** none
- **Unvisited:** none beyond Phase 1
- **Open discoveries:** none

## Discoveries

## Retrospect
- **What changed in our understanding:** a focus rule belongs to every command that can move focus, not to the one that prompted it. Fronting a tab moves focus by itself (the editor's focus-on-front), so "do not ask for focus" was not enough.
- **Assumptions that held:** `showPanel` was the right seam; one store value serves both `focus.right_tab` and the refusal; the phone's stand-in client covers the TLS leg.
- **Assumptions that were wrong:** that checking Send alone with the picker open proved the approved rule. The real flow is dictate, then Send, and it broke the rule one step earlier. verify-self missed it; the code review found it by reading.
- **Approach delta:** `returnFocusToTerminal` became the shared `mayTakeFocus`; CodeMirror's `autoFocus` prop was replaced by our own effect.
