# `herdr-tokenmaxx` (`ccstat.tokenmaxx`) — Herdr TUI (`0.9.1+`) Plugin

Terminal plugin for **Herdr TUI (`0.9.1+`)** backed by `ccstat quota`.

> Looking for the native GUI mod for **Herdr Desktop (`/Applications/Herdr.app`)**? See [`integrations/herdr-desktop-tokenmaxx`](../herdr-desktop-tokenmaxx/README.md), which runs as a native GPUI mod with sidebar widgets, clickable overlays, and in-app toasts across macOS, Linux, and Windows.

## Features (Verified Against Herdr `0.9.1+`)

- **`[ui] tab_bar_right` array syntax**: Uses Herdr `0.9.1`'s tagged command entry array (`type = "command"`, `interval_seconds = 15`, `timeout_seconds = 3`) and strictly caps output at **78 chars** (inside Herdr's 80-char hard limit).
- **Cache-first statusline**: Reads the OS cache written by `ccstat` (`~/Library/Caches/ccstat/quota-snapshot.json` on macOS, `~/.cache/ccstat/quota-snapshot.json` on Linux, `%LOCALAPPDATA%\ccstat\quota-snapshot.json` on Windows) directly when fresh (sub-5ms), recomputes reset countdowns live from `resets_at`, and falls back to `[STALE]` cache output if `ccstat` times out.
- **Sidebar `$quota` metadata sync**: `[[startup]]` and `[[events]]` (`workspace.created`) populate `$quota` on workspaces via `herdr workspace report-metadata --source plugin:ccstat.tokenmaxx`.
- **Kickoff prompt actions**: `Tokenmaxx: copy kickoff prompt` copies the prompt (filled with live quota) and confirms with a toast. `Tokenmaxx: edit kickoff prompt` opens the template in `$VISUAL`/`$EDITOR` in a popup. The template is shared with Pi and Herdr Desktop (see [the kickoff prompt](../../README.md#the-kickoff-prompt)).
- **Rate-limit-safe alert coalescing & delivery tracking**: Coalesces simultaneous alerts into one `herdr notification show` call (1-second API rate limit), invokes `ccstat quota --alerts-only --json --no-cooldown --no-webhook` so dry-runs never burn shared cooldowns, checks `result.shown` before recording local state (`herdr-tui-alerts.json`), and supports optional `--wake-desktop` / `--notify-os`.

## Install per Platform

### macOS & Linux (Full Plugin Support)

Requirements: `ccstat` built via `cargo install --path .`, Herdr CLI (`0.9.1+`), and Node.js (`>= 18`).

```bash
cd /path/to/token-stats
cargo install --path .
herdr plugin link ./integrations/herdr-tokenmaxx
```

Add the snippets from [`config.example.toml`](./config.example.toml) to `~/.config/herdr/config.toml` (remembering `[ui.toast] delivery = "herdr"` because Herdr defaults toast delivery to `"off"`), then reload:

```bash
herdr server reload-config
```

### Windows Notes

- `herdr-plugin.toml` declares `platforms = ["macos", "linux"]` because its hooks execute via `bash`.
- On **Windows native PowerShell / cmd**, run Herdr's built-in `tab_bar_right` entry directly against `ccstat` or Node without `bash`:
  ```toml
  [ui]
  tab_bar_right = [
    { type = "command", command = "node C:/path/to/token-stats/integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs statusline", interval_seconds = 15, timeout_seconds = 3 },
  ]
  ```
- Under **WSL**, follow the standard **Linux** instructions inside your WSL distro (ensuring `ccstat` and `herdr` run in the same Linux environment).
- For native GUI widgets & toasts on Windows, use [`herdr-desktop-tokenmaxx`](../herdr-desktop-tokenmaxx/README.md).

## Commands

```bash
# Cache-first statusline (<= 78 chars for tab_bar_right)
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs statusline

# Sync workspace `$quota` token for sidebar display
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs sync-sidebar [--workspace <id>] [--dry-run]

# Interactive popup dashboard ([r] refresh, [n] notify alerts, [q] close)
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs dashboard [--once]

# Coalesced notification check (optional Desktop mod wakeup & macOS Notification fallback)
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs notify [--dry-run] [--wake-desktop] [--notify-os]

# Quiet summary toast
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs summary [--dry-run]

# Copy the kickoff prompt to the clipboard (pbcopy, wl-copy, xclip or xsel), or print it with --dry-run
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs copy-prompt [--dry-run]

# Edit the kickoff prompt template in $VISUAL / $EDITOR
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs edit-prompt

# Background watcher polling every 5 minutes
node ./integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs watch [--interval 300] [--wake-desktop] [--notify-os]
```
