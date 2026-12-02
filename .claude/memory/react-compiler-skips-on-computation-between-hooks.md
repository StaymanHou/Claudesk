---
name: react-compiler-skips-on-computation-between-hooks
description: The React Compiler lint (`react-hooks/preserve-manual-memoization`) skips a WHOLE component when plain (non-hook) computations sit between hook calls, and its errors point at unrelated useCallbacks; derive values after the last hook.
metadata:
  type: project
---

**Symptom (M19 WP4 Phase 1, `ProjectModelCell.tsx`, 2026-12-02):** after adding
`const rowAgent = knownAgent(agent); const rowCaps = …agentCaps(rowAgent)` right after a `useMemo`
and before the next `useState`, `eslint` reported **6–7 `Compilation Skipped: Existing memoization
could not be preserved` errors** on `useCallback`s that had nothing to do with the change (e.g.
"inferred dependency was `setEditingProfile`, but the source dependencies were [projectPath, …]").
HEAD linted clean. Moving the `useMemo` call into a different shape did not help.

**Cause:** the compiler models the component as one dataflow graph; a non-hook computation
interleaved with hook calls changes how it infers the later callbacks' dependencies, so it bails on
the whole component and blames whichever memoized callbacks it can no longer preserve.

**Fix that worked (bisected):** keep the hook section contiguous and put every derived value
(`rowAgent`, `hasModelLine`, `hasProfileLine`, the line-builder results) **after the last hook
call**, next to the other render-time derivations. A pure call inside a `useMemo` body
(`useMemo(() => f(knownAgent(agent)), [agent])`) was fine.

**How to apply:** when this lint fires on callbacks you did not touch, look for a plain `const` you
added BETWEEN hooks before rewriting any callback. Related: [[react19-unmounted-setstate-is-silent]].
