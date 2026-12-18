---
workflow: task
state: close (complete)
completed: 2026-12-18
created: 2026-12-18
drive_mode: autopilot
docs-only: false
---

# Task: PiP panel stuck on one desktop (SURFACE-2026-12-18-PIP-STUCK-ON-ONE-DESKTOP)

**Workflow:** task
**State:** Completed 2026-12-18
**Created:** 2026-12-18

## Problem Statement
The PiP NSPanel shows only on the desktop (Space) it was summoned on, not on the others, even with PiP mode **On**. The panel is built to join all Spaces, so either that setting doesn't hold at runtime or macOS 27 no longer honours it for this panel.

## Context
- Backlog facts: `workflow-system/state/backlog.md` → `SURFACE-2026-12-18-PIP-STUCK-ON-ONE-DESKTOP` (one display, 4 Spaces, no Dock "Assign To" binding, macOS 27.2.1 since 2026-11-11, installed 0.11.3, `tauri` 2.11.2 / `tauri-nspanel` `a3122e8` unchanged across v0.10.1–v0.11.3).
- Build/show path: `src-tauri/src/pip/commands.rs` → `pip_set_visible` (the single show/hide path; the build sets `.level(Floating)` + `CollectionBehavior::new().can_join_all_spaces().full_screen_auxiliary().stationary()`; show = `order_front_regardless`, hide = `orderOut:`).
- Other AppKit calls on the live panel: `pip_resize` (`setContentSize:` + `anchor_top_right` → `setFrameOrigin:`), `pip_move` (`setFrameOrigin:`), `teardown`.
- Static read (plan time): `tauri-nspanel` `builder.rs` applies `setCollectionBehavior:` AFTER window creation (so tao's create-time `set_visible_on_all_workspaces(false)` cannot clear it); no other code in the app or tao calls `setCollectionBehavior:` later. So nothing obvious clears it, which is why the live read (T1) comes first.
- ⚠️ Main-thread rule (`docs/lessons/pip-nspanel-main-thread.md`): any new AppKit call stays inside a `#[command]` body or is marshalled through `run_on_main_thread`.
- ⚠️ Never touch the prod app (memory `never-touch-the-prod-app-or-its-listener`): reproduce on the **dev** identity's own PiP, kill only PIDs we launched.

## Hypotheses (ordered)
- **H1:** the live panel's `collectionBehavior` does not have `CanJoinAllSpaces` (something resets it after build or show).
- **H2:** the bits are intact, but macOS 27 no longer carries this window (a non-activating Floating panel in a Regular-policy app) to other Spaces. Candidate fixes: re-apply the behaviour after each show; drop `stationary`/`fullScreenAuxiliary` (in case a combination is now rejected); on `NSWorkspaceActiveSpaceDidChangeNotification`, re-front the panel (main thread); a higher level.
- **H3:** it is a WindowServer/Spaces state problem on this Mac only (e.g. the window was assigned to one Space). It would reproduce with the installed release but not with a fresh dev panel.

## Instruments
- **Live AppKit read:** a temporary debug log (or dev-only command) printing `collectionBehavior` (raw bits), `level`, `isOnActiveSpace`, `isVisible` and `windowNumber` after build, after each show, and after resize/move.
- **Spaces membership without switching desktops:** SkyLight's private `CGSCopySpacesForWindows(conn, kCGSAllSpacesMask, [wid])` via Python `ctypes`, which lists which Spaces a window number belongs to. A window that joins all Spaces should report all 4 user Spaces (or none, depending on how macOS reports sticky windows; calibrate on a known sticky window, e.g. a menu-bar item or Claudesk's own tray popover, as the positive control).
- **Cross-Space visual check:** switching Spaces moves the operator's screen, so the final "visible on desktop 3" judgment is the operator's (one check at task-verify), unless the SkyLight read proves it alone.

## Work Tree

- [x] T1 Reproduce on the dev app + read the live panel state (behaviour bits, level, Spaces membership for the dev PiP AND the installed prod PiP's window, read-only)
  - Installed PiP (wid 113, built ~08:16 after the 08:11 reboot): `SLSCopySpacesForWindows` → `[1]` only. Positive control: Finder's desktop window → `[6, 5, 1, 4]` (all 4 Spaces), so the instrument reads sticky windows correctly.
  - Fresh dev PiP: `collectionBehavior=0x111` (CanJoinAllSpaces|Stationary|FullScreenAuxiliary), level 4, Spaces `[6, 5, 1, 4]`.
  - Did NOT un-stick a fresh panel: hide/show cycle, `pip_move` drag, mode Off→On, display sleep/wake (`pmset displaysleepnow`, 15:15:29–33, operator-approved).
  - Stripping the behaviour to 0x0 → `[4]` (the stuck shape); re-setting 0x111 → all 4 Spaces again (cure proven for a real value change).
  - Nothing in the app/Tauri/tao calls `setCollectionBehavior:` after build (only tao's `set_visible_on_all_workspaces`, never called). Cross-process `SLSGetWindowTags` reads 0 for every window (even Finder's): useless instrument.
- [x] T2 Decide: the installed panel lost all-Spaces membership on the macOS side after build; trigger not reproduced (H1-in-process refuted, H2 refuted for a fresh panel). Fix = self-heal on Space change (operator steered away from a reboot as a fix: a post-reboot panel got stuck too).
- [x] T3 Fix: `install_space_change_rejoin` (NSWorkspace active-Space observer on the main queue, from `.setup()`) → `rejoin_all_spaces_if_stranded` (shown && !isOnActiveSpace → clear + re-set `pip_collection_behavior()` + order_front_regardless); build now applies the same single constant; `block2 = "0.6"` (already in the lock).
- [x] T4 Tests: `rejoin_only_a_shown_panel_left_off_the_active_space` (decision) + `setup_installs_the_space_change_rejoin_observer` (live-caller guard, comment-stripped; mutation-proven: commenting out the `.setup()` call turns it red). TEMP-DIAG removed (grep clean). `pnpm verify:auto` EXIT=0, 80s.
- [x] T5 Live A/B on the dev app (heal toggled by a TEMP-DIAG switch, same panel wid 1573): heal OFF + stranded (0x0, `[1]`) → operator saw no PiP on desktop 3, log `heal disabled: left stranded` on each switch (so `isVisible` reads true for an off-Space panel: the gate works); heal ON → operator saw the dev PiP appear on desktop 3, log `re-joined all Spaces`, membership `[6, 1, 5, 4]`; the installed PiP (no fix) stayed `[1]`.

## Current Node
- **Path:** Task > verify (complete)
- **Active scope:** all complete, ready for close
- **Blocked:** none
- **Unvisited:** none
- **Open discoveries:** none

## Discoveries
<!-- Format: [SURFACED-<date>] <target node> — <summary>
     Each entry is also logged to workflow-system/state/backlog.md -->

## Verification Observable

**Observable:** The final (diagnostics-free) dev build starts with the Space-change observer installed and no panic, and a freshly built On-mode PiP is a member of every user Space.
**Verification command:** `env -u <Claude markers> pnpm tauri:dev` → open scratch-a via the bridge → `scratchpad/pip/spaces <dev-pid>` (SkyLight `SLSCopySpacesForWindows`) + `grep -E "panicked|error" dev.log`
**Expected result:** the dev process is alive, no `panicked` in its log, and the layer-4 PiP window reports all 4 user Spaces (`[1, 4, 5, 6]` in any order), matching the Finder-desktop positive control.
(The stranded → re-joined path itself was proven live at act T5 on the same `rejoin_all_spaces_if_stranded` body, operator-observed on desktop 3; the final code removes only the TEMP gate that was `true` in that run.)

## Verification Result

**Status:** PASS
**Date:** 2026-12-18
**Evidence:** dev PID 60495 alive (`STAT S`) after setup; `grep -c panicked dev2.log` → `0`, no `error`/`warning` lines; `spaces 60495` → `pid 60495 wid 1623 layer 4 onscreen true … spaces [6, 5, 4, 1]`; control `Finder wid 38 … spaces [6, 5, 4, 1]`.
**Notes:** The final build installs the observer cleanly and the shared-constant build path keeps a fresh PiP on every Space; the heal path was operator-observed at act T5 (stuck on desktop 3 with the heal off, appeared with it on).

## Retrospect
- **What changed in our understanding:** The installed PiP is not hidden by macOS: the window server has it as a member of ONE Space (`[1]`) while a fresh panel with the same code joins all four. Space membership is readable from outside, without switching desktops, via SkyLight `SLSCopySpacesForWindows`, which made the whole investigation possible without moving the operator's screen except for two deliberate checks.
- **Assumptions that held:** The fault is panel/macOS-level, not Auto's focus logic. Re-applying the behaviour cures a stranded panel when the value really changes (0x0 → 0x111).
- **Assumptions that were wrong:** (1) "Something in our code resets the behaviour": nothing in the app, Tauri or tao calls `setCollectionBehavior:` after build. (2) "The window is built visible before the flag is set, so it never becomes sticky": a fresh panel IS sticky. (3) "Display sleep/wake un-sticks it": refuted live (15:15:29–33). The trigger stays unknown; the fix heals rather than prevents.
- **Approach delta:** The plan's fix candidates included re-applying after each show; the evidence pointed instead at a Space-change observer (On mode never re-shows, so a show-time re-apply could never fire). A temporary heal on/off switch let the operator see stuck vs fixed on the same panel, which the operator asked for before the fixed-state check.

## Appendix: `spaces.swift` (read-only Space-membership probe)
Build with `swiftc -O spaces.swift -o spaces`; run `./spaces <owner-pid> [<pid>…]`. The PiP is the `layer 4` window; a sticky window lists every user Space.

```swift
import Foundation
import CoreGraphics
// Read-only: list windows of a given owner PID, with the Spaces each belongs to.
typealias ConnFn = @convention(c) () -> Int32
typealias SpacesFn = @convention(c) (Int32, Int32, CFArray) -> Unmanaged<CFArray>?
typealias ManagedFn = @convention(c) (Int32) -> Unmanaged<CFArray>?
typealias ActiveFn = @convention(c) (Int32) -> UInt64
let h = dlopen("/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight", RTLD_NOW)
let conn = unsafeBitCast(dlsym(h, "SLSMainConnectionID"), to: ConnFn.self)()
let spacesFor = unsafeBitCast(dlsym(h, "SLSCopySpacesForWindows"), to: SpacesFn.self)
let managed = unsafeBitCast(dlsym(h, "SLSCopyManagedDisplaySpaces"), to: ManagedFn.self)
let active = unsafeBitCast(dlsym(h, "SLSGetActiveSpace"), to: ActiveFn.self)
print("active space:", active(conn))
if let m = managed(conn)?.takeRetainedValue() as? [[String: Any]] {
  for d in m { if let ss = d["Spaces"] as? [[String: Any]] { print("display spaces:", ss.map { "\($0["ManagedSpaceID"] ?? "?")(type \($0["type"] ?? "?"))" }) } }
}
let pids = CommandLine.arguments.dropFirst().compactMap { Int($0) }
let info = CGWindowListCopyWindowInfo([.optionAll], kCGNullWindowID) as! [[String: Any]]
for w in info {
  guard let pid = w[kCGWindowOwnerPID as String] as? Int, pids.contains(pid) else { continue }
  let wid = w[kCGWindowNumber as String] as! Int
  let layer = w[kCGWindowLayer as String] as? Int ?? -1
  let onscreen = w[kCGWindowIsOnscreen as String] as? Bool ?? false
  let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
  let name = w[kCGWindowName as String] as? String ?? ""
  let arr = [wid] as CFArray
  let sp = (spacesFor(conn, 0x7, arr)?.takeRetainedValue() as? [Any]) ?? []
  print("pid \(pid) wid \(wid) layer \(layer) onscreen \(onscreen) name '\(name)' bounds \(b["Width"] ?? "?")x\(b["Height"] ?? "?") @\(b["X"] ?? "?"),\(b["Y"] ?? "?") spaces \(sp)")
}
```
