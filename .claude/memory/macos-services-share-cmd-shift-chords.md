---
name: macos-services-share-cmd-shift-chords
description: Checking a ⌘⇧ chord is free needs `pbs -dump`; text Services' key equivalents are not in symbolichotkeys or NSUserKeyEquivalents.
metadata:
  type: project
---

Before choosing a new ⌘⇧+letter chord, check **`/System/Library/CoreServices/pbs -dump`** as well as `defaults read com.apple.symbolichotkeys` and `NSUserKeyEquivalents`. Text Services carry their own key equivalents, which appear only in the `pbs` dump (an uppercase `default = M` means ⌘⇧M). On this Mac (2026-12-18): **M** = Terminal "Open man Page in Terminal", **A** = Terminal "Search man Page Index", **F** = Spotlight, **L** = Safari web search, **Y** = Stickies "Make Sticky", **B** = Bluetooth send.

**Why:** M21 WP1 first reported ⌘⇧M "free" from the plists alone; the Services binding showed up only in `pbs -dump`. Claudesk already ships ⌘⇧A, ⌘⇧F and ⌘⇧L beside same-chord text Services, and they work (a Service needs a text selection, and the capture-phase chord handles the key), so sharing a chord with a text Service is an accepted class, not a blocker (operator, 2026-12-18, kept ⌘⇧M).

**How to apply:** when picking a chord, run the `pbs -dump` scan (a python regex over `NSKeyEquivalent … default = "<X>"` blocks, then read the block's `NSMenuItem` and `NSBundleIdentifier`), name any Service hit, and keep the real-keystroke check **with text selected** on the installed build. Related: [[cmd-shift-digit-reserved-for-filmstrip]], [[agent-cannot-send-real-keystrokes-to-dev-app]].
