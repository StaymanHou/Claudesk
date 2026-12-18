---
name: read-window-space-membership-via-skylight
description: Read which macOS Spaces (desktops) ANY process's window belongs to, without switching Spaces, via SkyLight SLSCopySpacesForWindows from a compiled Swift helper; Finder's desktop window is the positive control; SLSGetWindowTags cross-process is a false zero.
metadata:
  type: project
---

To check whether a window is on every desktop (e.g. the PiP NSPanel's `CanJoinAllSpaces`) **without
moving the operator's screen**, ask the window server directly (found 2026-12-18, task
`pip-stuck-on-one-desktop`):

- `dlopen` `/System/Library/PrivateFrameworks/SkyLight.framework/SkyLight`, `dlsym`
  `SLSMainConnectionID` and `SLSCopySpacesForWindows(cid, 0x7, [wid] as CFArray)`; get window ids +
  owner PID + layer from `CGWindowListCopyWindowInfo([.optionAll], …)`. Works on OTHER processes'
  windows (read-only; safe on the installed prod app). `SLSGetActiveSpace` and
  `SLSCopyManagedDisplaySpaces` give the active Space and the user Space ids.
- Compile it (`swiftc -O`); there is no pyobjc on this Mac. Full source: the archived WIP
  `workflow-system/state/archive/pip-stuck-on-one-desktop.md` → "Appendix: `spaces.swift`".
- **Reading it:** a sticky window lists EVERY user Space (e.g. `[6, 5, 1, 4]`); a stranded one lists
  one. **Positive control:** Finder's desktop window (layer ≈ −2147483603) lists all Spaces. The PiP
  is the `layer 4` window of the app's PID.
- ⚠️ `SLSGetWindowTags` on another process's window returns tags `0x0` for everything, Finder's sticky
  window included: a false negative, never evidence of "not sticky".
- `kCGWindowIsOnscreen` can read `true` for a window whose Space list excludes the active Space;
  trust the Space list.

Related: [[verify-native-pty-via-ps-screencapture-stderr]], [[never-touch-the-prod-app-or-its-listener]].
