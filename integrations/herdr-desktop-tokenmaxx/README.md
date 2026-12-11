# `herdr-desktop-tokenmaxx` — Herdr Desktop (`dev.herdr.app`) Native GPUI Mod

Native JavaScript GPUI mod for **Herdr Desktop (`v0.1.21+`)** displaying live `ccstat quota` headroom, reset countdowns, surplus alerts, and one-click token-maxxing prompts on **macOS**, **Linux**, and **Windows**.

> Why a separate mod? Herdr Desktop runs its own GPUI mod runtime (`mods/` + `herdr-app.sock`), separate from the Herdr TUI socket (`herdr.sock`). See [`integrations/herdr-tokenmaxx`](../herdr-tokenmaxx/README.md) for the TUI plugin.

## Features

- **Compact Sidebar Card (`view: "sidebar"`)**: Theme-aware status dot, top surplus headline (`PUSH!`), compact provider remaining pills (`codex 5h 88% · agy 5h 85%`), proportional progress bar, and live reset countdowns.
- **Interactive Overlay Dashboard (`mod.open {"name": "tokenmaxx"}`)**: Full scrollable provider/window table, live refresh (`Refresh Live`), alert test (`Test Alert`), one-click **Copy Kickoff Prompt** to paste into flagship/fast-mode sessions, and **New Tab** shortcut.
- **Clickable In-App Toasts + Sound**: Reads OS-specific cache files (`~/Library/Caches/ccstat/quota-snapshot.json` on macOS, `~/.cache/ccstat/quota-snapshot.json` on Linux, `%LOCALAPPDATA%\ccstat\quota-snapshot.json` on Windows) and falls back to `ccstat quota --json` with independent 30-minute cooldown deduplication in `localStorage`. Clicking a toast opens the full quota dialog; `playSound("done" | "blocked")` cues urgency.
- **Opt-in Dock Badge (macOS)**: Set `"dockBadge": true` in layout props to display `"MAX"` when `push_hard` capacity is ready or `"!"` when throttled/exhausted.
- **Safe offline check (`checking()`)**: Passes `herdr-app check` with zero background spawns or file mutations.

## Install & Validate per Platform

First ensure `ccstat` is installed (`cargo install --path .`) and `herdr-app` is on `PATH`.

### macOS & Linux

App home defaults to `~/.config/herdr-app` (or `$XDG_CONFIG_HOME/herdr-app`, overridable via `$HERDR_APP_HOME`):

```bash
cd /path/to/token-stats
./integrations/herdr-desktop-tokenmaxx/install.sh --with-layout
```

Switch Herdr Desktop to the cloned personal layout (`layouts/main-tokenmaxx.json`) via the Command Palette or CLI:

```bash
herdr-app do layout.switch '{"name":"main-tokenmaxx"}'
```

### Windows (PowerShell)

App home defaults to `$env:APPDATA\herdr-app` (or `$env:HERDR_APP_HOME`):

```powershell
$AppHome = if ($env:HERDR_APP_HOME) { $env:HERDR_APP_HOME } else { "$env:APPDATA\herdr-app" }
$ModDst  = "$AppHome\mods\tokenmaxx"

New-Item -ItemType Directory -Force -Path "$AppHome\mods" | Out-Null
if (Test-Path $ModDst) { Remove-Item -Recurse -Force $ModDst }
Copy-Item -Recurse C:\path\to\token-stats\integrations\herdr-desktop-tokenmaxx $ModDst

# Validate mod before opening Herdr Desktop:
herdr-app check $ModDst
```

To add the sidebar meter on Windows without overwriting shipped `main.json`, copy `layouts\main.json` to `layouts\main-tokenmaxx.json`, insert the `block` object from [`layout-snippet.json`](./layout-snippet.json) right before the `sidebar-footer` node, and switch layout:

```powershell
herdr-app do layout.switch '{"name":"main-tokenmaxx"}'
```

> Note: On macOS/Linux/Windows, if `ccstat` is installed outside the default GUI `PATH`, pass `"ccstatBin": "/abs/path/to/ccstat"` in `layout-snippet.json` `props`.

## Trigger Refresh / Alert Externally

```bash
herdr-app do tokenmaxx.refresh
herdr-app do tokenmaxx.alert
```
