# `herdr-tokenmaxx` (`ccstat.tokenmaxx`)

Herdr & Herdr Desktop (`/Applications/Herdr.app`) plugin for `ccstat quota`.

All quota math, pacing classification, cooldown deduplication, and reset tracking stay inside `ccstat` (`ccstat quota --json`, `--statusline`, and `--alerts-only --json`). This plugin provides:

1. **`tab_bar_right` statusline widget**: compact top-3 urgent/active window meter via `ccstat quota --statusline` (or `herdr-tokenmaxx.mjs statusline` with graceful fallback when `ccstat` is absent or slow).
2. **Popup Dashboard (`dashboard` pane)**: interactive popup showing progress bars, remaining percentages, reset countdowns, surplus pacing tags (`PUSH!`, `UPGRADE`, `OK`, `THROTTLE`, `EMPTY`), tier/fast-mode kickoff recommendations, credits, and provider warnings.
3. **Notification Dispatcher (`notify` / `summary` / `watch`)**: converts active alerts from `ccstat quota --alerts-only --json` into `herdr notification show <TITLE> --body <TEXT> --position ... --sound ...` calls, which Herdr delivers to both in-terminal TUI toasts and Herdr Desktop macOS notifications.

## Install / Link Locally

Make sure `ccstat` is on your `PATH` (or set `CCSTAT_BIN`), and Node.js (`>= 18`) is installed:

```bash
cd /Users/taylor/Documents/Projects/03-tools/token-stats
cargo install --path .
herdr plugin link ./integrations/herdr-tokenmaxx
herdr plugin enable ccstat.tokenmaxx
```

Add the `tab_bar_right` widget and optional keybindings from [`config.example.toml`](./config.example.toml) to `~/.config/herdr/config.toml`, then reload Herdr:

```bash
herdr server reload-config
```

## Commands

```bash
# Compact cached statusline (truncated cleanly for tab_bar_right)
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs statusline [--max-len 96]

# Full popup dashboard (interactive TTY keys: [r] refresh, [n] notify alerts, [q] close)
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs dashboard [--once] [--no-cache] [--interval 30]

# Check deduplicated alerts and trigger `herdr notification show` (no-op when quiet)
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs notify [--no-cache] [--no-cooldown] [--dry-run] [--position top-right] [--sound auto]

# Send a quiet single summary toast of active windows
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs summary [--dry-run]

# Background watcher loop polling deduplicated alerts every 5 minutes
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs watch [--interval 300]
```

## Background Polling (Optional)

Run `herdr-tokenmaxx.mjs watch --interval 300` in a background tmux/herdr service or macOS `launchd` agent so newly escalated alerts push directly to Herdr Desktop without manual key presses. Cooldown deduplication (`quota-alerts-state.json`, default 30m) prevents toast spam while immediately surfacing urgency escalations (`UPGRADE` → `PUSH!` or `Throttle`/`Exhausted`).
