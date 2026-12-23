---
workflow: task
state: Completed
created: 2026-12-23
docs-only: false
---

# Task: `run_command show_docs`, the phone's jump to a workspace's Docs tab

**Workflow:** task
**State:** Completed (2026-12-23)
**Created:** 2026-12-23

## Problem Statement
The companion link has no way to select a right-panel tab, so the phone lost its jump to Docs after sending a prompt.

## Context
- Source: `workflow-system/inbox/archive/2026-12-23-claudesk-companion-show-docs-command.md`
- As-built: `workflow-system/product/arch/companion-link.md` §E delta 2, §F `run_command` row.
- Rust: `companion_link/protocol.rs` `RunCommandName`. Only `FocusWorkspace` activates the window (`controller.rs`).
- Webview: `companionStore.ts` `companionCommands`; `linkBridge.ts`; `RightPanelHost`'s `showPanel` (what ⌘⇧K calls).
- Rulings: `show_docs` only, no general "show tab" request. Listed from the same `workflowFeaturesEnabled` funnel that renders the tab. The panel's own handle decides the refusal, so a stale list cannot make it answer ok.
- Key target: ⌘⇧K does not write the focus record, so `show_docs` does not either (after a delivered text it stays `prompt`). Tell the companion.

## Work Tree

- [x] T1 Rust: accept `show_docs`; test the parse and that the window is not activated
- [x] T2 webview: list it, route it to the panel's `showPanel("docs")`, refuse with `surface_absent` when there is no Docs tab
- [x] T3 tests through the real panel and the real Workspace (gate on/off, background/center stage, idempotent, record unchanged); mutation-proved
- [x] T4 stand-in client choice + arch §E/§F
- [x] T5 `pnpm verify:auto`, then a live check on the dev app
- [x] T6 reply to the companion's inbox with the build and the key-target answer

## Current Node
- **Path:** Task > done
- **Active scope:** none
- **Blocked:** none
- **Open discoveries:** none

## Discoveries

## Verification Observable

**Observable:** In the running app, with another app in front, `send_prompt` then `run_command show_docs` sends the prompt, fronts Docs and leaves the other app active; without a Docs tab it is `surface_absent`.
**Verification command:** `companion-request` events (the event Rust sends) into the dev app's webview over the MCP bridge, scratch workspaces a/b/c; `lsappinfo front` before and after.
**Expected result:** as stated, on center stage and in the background.

## Verification Result

**Status:** PASS
**Date:** 2026-12-23
**Evidence:** scratch-c listed `clear, session_restore, show_docs`. In the background: Prompt → Docs, center stage unmoved. On center stage: deliver, send, `show_docs` → `UserPromptSubmit` in `status-channel.log`, Docs in front and visible, a second `show_docs` keeps it, record stays `prompt`. scratch-a (non-default profile, gate on) does not list it and answers `surface_absent` "This workspace has no Docs tab right now.", front tab unchanged. Chrome was the front app at every check. Full gate green (4588 vitest; Rust 1797 lib + integration). Six mutants (five webview, one Rust), each caught.
**Notes:** Not covered live: the TLS leg (Rust tests cover the parse, the routing and no activation) and the real phone. The dev link is paired to the operator's phone, so the stand-in client was not paired over it.

## Retrospect
- **What changed in our understanding:** the Docs tab depends on the whole workflow funnel (profile, host, agent), not only on the setting: scratch-a and scratch-b have no Docs tab with workflow features on.
- **Assumptions that held:** `showPanel` was the right seam; ⌘⇧K does not write the focus record.
- **Assumptions that were wrong:** none of consequence.
- **Approach delta:** added `docsTabMatchesCommands.test.tsx` (real Workspace + real RightPanelHost), because the listing and the tab come from two separate calls of the funnel.
