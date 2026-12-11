# `herdr-tokenmaxx` (`ccstat.tokenmaxx`) — Herdr TUI (`0.9.1+`) Plugin

Terminal plugin for **Herdr TUI (`0.9.1+`)** backed by `ccstat quota`.

> Looking for the native GUI mod for **Herdr Desktop (`/Applications/Herdr.app`)**? See [`integrations/herdr-desktop-tokenmaxx`](../herdr-desktop-tokenmaxx/README.md) (which runs as a native GPUI mod with sidebar widgets, clickable overlays, and in-app toasts).

## What Changed for Verified Herdr `0.9.1+` Compliance

- **`[ui] tab_bar_right` array syntax**: Uses Herdr `0.9.1`'s tagged command entry array (`type = "command"`, `interval_seconds = 15`, `timeout_seconds = 3`) and strictly caps output at **78 chars** (inside Herdr's 80-char hard limit).
- **Cache-first statusline**: Reads `~/.cache/ccstat/quota-snapshot.json` directly when fresh (sub-5ms), recomputes reset countdowns live from `resets_at`, and falls back to `[STALE]` cache output if `ccstat` times out.
- **Sidebar `$quota` metadata sync**: `[[startup]]` and `[[events]]` (`workspace.created`) populate `$quota` on workspaces via `herdr workspace report-metadata --source plugin:ccstat.tokenmaxx`.
- **Rate-limit-safe alert coalescing & honest delivery tracking**: Coalesces simultaneous alerts into one `herdr notification show` call (1-second API rate limit), invokes `ccstat quota --alerts-only --json --no-cooldown --no-webhook` so dry-runs never burn shared cooldowns, checks `result.shown` before recording local state (`herdr-tui-alerts.json`), and supports optional `--wake-desktop` / `--notify-os`.

## Install / Link Locally

```bash
cd /Users/taylor/Documents/Projects/03-tools/token-stats
cargo install --path .
herdr plugin link ./integrations/herdr-tokenmaxx
```

Add the snippets from [`config.example.toml`](./config.example.toml) to `~/.config/herdr/config.toml` (remembering `[ui.toast] delivery = "herdr"` because Herdr defaults toast delivery to `"off"`), then reload:

```bash
herdr server reload-config
```

## Commands

```bash
# Cache-first statusline (<= 78 chars for tab_bar_right)
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs statusline

# Sync workspace `$quota` token for sidebar display
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs sync-sidebar [--workspace <id>] [--dry-run]

# Interactive popup dashboard ([r] refresh, [n] notify alerts, [q] close)
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs dashboard [--once]

# Coalesced notification check (optional Desktop mod wakeup & macOS Notification fallback)
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs notify [--dry-run] [--wake-desktop] [--notify-os]

# Quiet summary toast
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs summary [--dry-run]

# Background watcher polling every 5 minutes
./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs watch [--interval 300] [--wake-desktop] [--notify-os]
```
