# `agy` 1.5.21 hook payloads (M19 WP1 probe)

The hook stdin payloads Google's Antigravity CLI (`agy` 1.5.21) sent to a disposable command hook, captured live on 2026-12-01. They are the test input for M19 WP5 (the `agy` arm in `status_broadcaster::event_to_state`) and WP6 (the `claudesk-agy-hook` script). Design: `workflow-system/product/arch/agent-clis.md` §C. Probe record: the `m19-wp1-agy-probe` WIP/archive → "Probe results".

Each `.jsonl` file is **one scenario, in capture order**, one payload per line. Every line is a real payload: there are no header lines.

| File | Scenario | Sequence |
|---|---|---|
| `plain-turn.jsonl` | a first prompt answered with no tools | `SessionStart → PreInvocation → PostInvocation → Stop{fullyIdle:true}` |
| `ask-question.jsonl` | `agy` calls `ask_question`, waits, then gets the answer | `PreInvocation → PreToolUse(ask_question) → [waits for the human, no events] → PostToolUse(ask_question, same toolCall.id) → … → Stop{fullyIdle:true}` |
| `background-task.jsonl` | the turn ends while a `run_command` runs in the background | `… PreToolUse(run_command) … Stop{fullyIdle:false} → PostToolUse(run_command, same id, at completion) → PreInvocation (agent wakes) → … → Stop{fullyIdle:true}` |

**Scrubbing** (this is a public repo):
- `cwd` / `workspacePaths` are set to `/tmp/claudesk-scratch/scratch-a`.
- Paths under the home dir use `/Users/fixture-user` (absolute, as `agy` emits them).
- Conversation ids are replaced by fake UUIDs.
- `toolCall.id`s are replaced **consistently**, so a `PreToolUse`/`PostToolUse` pair for one call keeps one id.
- Everything else is verbatim, including field names, `stepIdx`, `invocationNum`, `fullyIdle`, `terminationReason` and `lastUserInput` (the probe's own prompts).

**Not here, recorded in the probe:** the denied first `ask_question` call. Its hook printed `{}`, which `agy` treats as a deny, so it has a `PreToolUse` and no `PostToolUse`. Also not here: the `PreToolUse` failure modes (exit 1, timeout).
