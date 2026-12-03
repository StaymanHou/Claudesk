---
name: macos-fs-copy-keeps-source-mtime
description: On macOS `std::fs::copy` keeps the SOURCE file's mtime, so a re-deployed file's mtime cannot prove a deploy ran; use ctime or a same-launch file's birth time
metadata:
  type: reference
---

On macOS, Rust's `std::fs::copy` (a `fcopyfile`/clone copy) gives the destination the **source file's mtime**, not
the copy time. A re-deployed hook script's mtime still showed the bundled resource's 16:43 hours after a launch
that had just re-copied it. So "the deployed file's mtime moved" is NOT a usable positive control that a deploy
(and the install after it) ran on a given launch.

**What works:** the file's **ctime** (`stat -f %Sc`), which every write moves, or the **birth time** of a file
the same launch creates fresh (e.g. a newly created `settings.json`). Seen at M19 WP6 Phase 3 verify-self
(2026-12-02): launch 2's install was proven to have run by the agy script's ctime and a new
`.claude/settings.json` birth time both reading 20:21:00, while `hooks.json` kept its mtime and inode (the
idempotent no-write).

**How to apply:** before using a timestamp as "this ran" evidence, check which timestamp the writer actually
moves. Related: [[observable-outcomes-execution-evidence]], [[verify-the-mutation-landed]].
