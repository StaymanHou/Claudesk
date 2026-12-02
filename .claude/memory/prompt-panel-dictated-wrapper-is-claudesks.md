---
name: prompt-panel-dictated-wrapper-is-claudesks
description: The Prompt panel's default-ON "dictated" toggle (paydown WP10) wraps every send in "[Dictated via speech recognition — may contain transcription errors.] … [End dictated section.]" — Claudesk's own text, not the receiving agent's; check the sender before attributing a wrapper to an external CLI.
metadata:
  type: project
---

**What it is:** `src/components/workspace/prompt/` — the Prompt panel has a "dictated" toggle,
**checked by default** (paydown-2026-11-27 WP10; pinned in `promptSendWiring.test.tsx` → "the
dictated toggle reaches the send"). When on, the sent text is wrapped in
`[Dictated via speech recognition — may contain transcription errors.]` … `[End dictated section.]`
inside the bracketed-paste envelope, for ANY agent (Claude Code and `agy` alike).

**The mistake (M19 WP4 Phase 3 verify-self, 2026-12-02):** reading `agy`'s buffer after a Prompt
panel send showed the markers around the prompt, and the agent told the operator it was `agy`'s own
handling of a paste ("agy presents pasted input to its model as possibly-noisy dictation"). The
operator ruled on that wrong premise; it was corrected at verify-codify when the test file was read.

**How to apply:** when captured output shows framing text around what Claudesk sent (a wrapper,
prefix, marker), grep Claudesk's own sender path (`prompt/`, `autoResumeFire.ts`, `stagedPayload`)
for the string BEFORE attributing it to the receiving CLI. Related:
[[handoff-detail-can-be-wrong-while-its-conclusion-is-right]].
