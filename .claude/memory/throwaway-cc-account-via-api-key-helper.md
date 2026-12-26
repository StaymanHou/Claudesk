---
name: throwaway-cc-account-via-api-key-helper
description: How to run a real, idle Claude Code against a throwaway config dir (no login, no real account) to probe its startup questions, trust or bypass records
metadata:
  type: reference
---

To probe Claude Code's startup (trust question, Bypass Permissions warning, status file) without touching a real account or profile (worked 2026-12-26, CC 2.1.358):

- A temp folder as `CLAUDE_CONFIG_DIR` with `.claude.json` = `{"hasCompletedOnboarding": true, "lastOnboardingVersion": "<version>", "theme": "dark"}` and `settings.json` = `{"apiKeyHelper": "echo sk-ant-api03-dummy"}`. It reaches `idle` in 1-2 s and spends nothing; never submit a prompt.
- An `ANTHROPIC_API_KEY` env var works too, but then the key's last 20 characters must be in `.claude.json` → `customApiKeyResponses.approved`, or CC asks about the key first. Strip `CLAUDE*` from the env.
- **Inside the dev app:** add the folder to the dev `profiles.json` (`{name, config_dir, provenance: "adopted"}`) and point a dev `projects.json` row's `profile` at it. ⚠️ A profile row is NOT spawned with `--permission-mode bypassPermissions`: for the bypass warning the profile's `settings.json` needs `permissions.defaultMode: "bypassPermissions"`.
- ⚠️ `claudesk-scratch` is already trusted in the default profile, so its folders never ask. For a trust question use folders elsewhere (two listed siblings make their parent a "place").

Related: [[companion-link-live-check-with-stand-in-phone]], [[cc-trust-dialog-defaults-to-exit]].
