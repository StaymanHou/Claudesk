# `agy` 1.5.22 hook payloads (M19 WP6 Phase 1 probe)

The hook stdin payloads Google's Antigravity CLI (`agy` 1.5.22) sent to a disposable command hook, captured live on 2026-12-02 by the WP6 Phase 1 probe (workspace `.agents/hooks.json` in a scratch dir, print mode). They are the test input for WP6's `claudesk-agy-hook.pl` **subagent filter** and its **privacy** rule. Design: `workflow-system/product/arch/agent-clis.md` §C point 2–3. Probe record: the `m19-wp6-agy-hooks-install` WIP/archive → "Probe results". The 1.5.21 fixtures (`../agy-hooks-1.5.21/`) stay the source for the plain-turn, `ask_question` and background-task sequences.

| File | Scenario | What it carries |
|---|---|---|
| `subagent.jsonl` | the main agent delegates `echo sub-ok` to a subagent and waits for its report | Two conversations: the main one (`…101`, `rootConversationId == conversationId`) and the subagent (`…102`, `rootConversationId` = the main one). The subagent's `Stop{fullyIdle:true}` lands AFTER the main agent's `PreInvocation` and BEFORE the main agent's last `Stop{fullyIdle:true}`: unfiltered, the dot would read Idle mid-turn. The subagent's `PostToolUse(run_command)` carries 1.5.22's new `result` field (the tool's output), which the script must never forward. |

1.5.22 vs 1.5.21: no field removed; `rootConversationId` added on every event, `result` added on `PostToolUse`.

**Scrubbing** (this is a public repo), the same rules as the 1.5.21 set:
- `cwd` / `workspacePaths` are set to `/tmp/claudesk-scratch/scratch-a`.
- Paths under the home dir use `/Users/fixture-user`.
- Conversation ids are replaced by fake UUIDs, **consistently**, so the `conversationId` / `rootConversationId` relation is kept.
- `toolCall.id`s are replaced consistently.
- Everything else is verbatim, including `lastUserInput` (the probe's own prompt) and `result` (the probe command's output).
