---
name: verify-dev-app-hidden-or-locked
description: Hide the dev app by PID (window.hide is not permitted), detect a screen lock via ioreg, and prove event delivery with a bridge-registered listener.
metadata:
  type: project
---

To check what the dev app's webview does **while hidden or while the screen is locked** (M21 WP1, 2026-12-18):

- **Hide it by PID, never by name.** `plugin:window|hide` is refused (`core:window:allow-hide` is not in the capability set). Use `osascript -e 'tell application "System Events" to set visible of (first process whose unix id is <pid>) to false'` with the PID of the `target/debug/claudesk` you launched. A name-based target can hit the prod app.
- **Detect the lock without touching anything:** `ioreg -n Root -d1 | grep -q CGSSessionScreenIsLocked` (the key is present only while locked). Poll it before and after the action, so the event's timestamp can be shown to fall inside the locked interval. Locking needs the operator (⌃⌘Q) on a cue: they reply "go", then lock.
- **Register a listener from the bridge:** `__TAURI_INTERNALS__.invoke('plugin:event|listen', {event, target:{kind:'Any'}, handler: __TAURI_INTERNALS__.transformCallback(cb)})`, and keep the results on `window` (an async `execute_js` times out but keeps running). Emit from the backend with the bridge's `ipc_emit_event`. Unlisten with `plugin:event|unlisten {event, eventId}` afterwards.
- **Import a Vite dep in the bridge** (e.g. to build a CM6 `EditorView`): read `/node_modules/.vite/deps/_metadata.json`, then `import('/node_modules/.vite/deps/' + optimized[name].file + '?v=' + browserHash)`.
- **Result:** WKWebView handled the event (CM6 transaction, `localStorage`, `invoke`) in 2–7 ms visible, hidden, after 196 s hidden and with the screen locked. No rAF is needed for an event handler (rAF itself still stops, see [[hidden-dev-window-blocks-raf-and-term-spawn]]).

**Why:** the companion link routes phone requests through the webview, so "does it work while Claudesk is hidden or the Mac is locked" is a verification question that will recur (WP4's live checks, WP6).

**How to apply:** stop the dev app, its Vite and the `pnpm tauri:dev` launcher by PID afterwards (check the start times, see [[never-touch-the-prod-app-or-its-listener]]). Related: [[mcp-bridge-execute-js-timeout-keeps-running]], [[drive-native-menu-via-event-emit]], [[verify-self-dev-vs-prod-process-name-collision]].
