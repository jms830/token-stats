# `herdr-desktop-tokenmaxx` — Herdr Desktop (`dev.herdr.app`) Native GPUI Mod

Native JavaScript GPUI mod for **Herdr Desktop (`/Applications/Herdr.app` `v0.1.21+`)** displaying live `ccstat quota` headroom, reset countdowns, surplus alerts, and one-click token-maxxing prompts.

> Why a separate mod? Herdr Desktop runs an independent GPUI mod runtime (`~/.config/herdr-app/mods/`) and control socket (`herdr-app.sock`), separate from the Herdr TUI socket (`herdr.sock`). See [`integrations/herdr-tokenmaxx`](../herdr-tokenmaxx/README.md) for the TUI plugin.

## Features

- **Compact Sidebar Card (`view: "sidebar"`)**: Theme-aware status dot, top surplus headline (`PUSH!`), compact provider remaining pills (`codex 5h 88% · agy 5h 85%`), proportional progress bar, and live reset countdowns.
- **Interactive Overlay Dashboard (`mod.open {"name": "tokenmaxx"}`)**: Full scrollable provider/window table, live refresh (`Refresh Live`), alert test (`Test Alert`), one-click **Copy Kickoff Prompt** to paste into flagship/fast-mode sessions, and **New Tab** shortcut.
- **Clickable In-App Toasts + Sound**: Polls `~/.cache/ccstat/quota-snapshot.json` (and runs `ccstat quota --json` when needed) with independent 30-minute cooldown deduplication in `localStorage`. Clicking a toast opens the full quota dialog; `playSound("done" | "blocked")` cues urgency.
- **Opt-in Dock Badge**: Set `"dockBadge": true` in layout props to display `"MAX"` when `push_hard` capacity is ready or `"!"` when throttled/exhausted.
- **Safe offline check (`checking()`)**: Passes `herdr-app check` with zero background spawns or file mutations.

## Install & Validate

```bash
cd /Users/taylor/Documents/Projects/03-tools/token-stats
./integrations/herdr-desktop-tokenmaxx/install.sh --with-layout
```

Then switch Herdr Desktop to the cloned personal layout (`layouts/main-tokenmaxx.json`) via command palette or:

```bash
herdr-app do layout.switch '{"name":"main-tokenmaxx"}'
```

Trigger a live refresh or alert check externally from `herdr-tokenmaxx` (or CLI):

```bash
herdr-app do tokenmaxx.refresh
herdr-app do tokenmaxx.alert
```
