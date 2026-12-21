# `pi-tokenmaxx`

Pi Coding Agent TypeScript extension for `ccstat quota` — giving Pi interactive users, subagents, and routing extensions zero-token visibility into live subscription headroom, reset timers, and tokenmaxx recommendations across **macOS**, **Linux**, and **Windows**.

All quota collection, pacing math, caching, and alert state stay inside the `ccstat` CLI. This extension discovers `ccstat` automatically (`$CCSTAT_BIN`, `PATH`, `~/.cargo/bin`, `~/.local/bin`, or `%USERPROFILE%\.cargo\bin\ccstat.exe` on Windows) and consumes `ccstat quota --json`, `ccstat quota --alerts-only --json`, and `ccstat quota --statusline`.

## Features

1. **`/quota` Interactive Command**
   - `/quota` — show full multi-provider buckets, progress bars, reset countdowns, and tier/fast-mode kickoff recommendations.
   - `/quota zai --fresh` — filter to a single provider (`codex`, `antigravity`, `zai`, `cliproxy`, `claude`, `all`) and bypass cache.
   - `/quota --alerts` — show newly triggered/active tokenmaxx alerts only.
   - `/quota prompt` — put the kickoff prompt, filled with live quota, in Pi's input box.
   - `/quota prompt edit` — edit the kickoff prompt template in Pi's editor. It's the same file Herdr Desktop and the Herdr TUI plugin use (see [the kickoff prompt](../../README.md#the-kickoff-prompt)).
   - `/quota prompt reset` / `/quota prompt path` — restore the default template, or show where it's saved.
2. **`get_quota_status` Agent Tool**
   - Lets Pi agents and orchestrator routers inspect remaining capacity, reset windows, and `recommended_action` (`push_flagship_fast`, `upgrade_tier`, `maintain`, `downgrade_tier`, `switch_provider`) cleanly before deciding whether to run a higher-tier model or fast mode.
3. **Throttled Status Bar Readout (`tokenmaxx-quota`)**
   - Refreshes asynchronously in the background on `session_start` and `turn_end` with a minimum cooldown (`45s` default) and bounded timeout (`3.5s`) so Pi turns never block even if upstream providers are slow or offline.

## Installation per Platform (macOS, Linux, Windows)

First install the `ccstat` CLI binary from the repository root (`cargo install --path .`), then add `pi-tokenmaxx` to Pi:

### Option 1 — Recommended (`pi install`, all OSes)

Works identically in **macOS**, **Linux**, and **Windows PowerShell**:

```bash
pi install /path/to/token-stats/integrations/pi-tokenmaxx
pi list
```

### Option 2 — Manual Extension Link / Copy

- **macOS & Linux (`bash` / `zsh`):**
  ```bash
  ln -s /path/to/token-stats/integrations/pi-tokenmaxx "$HOME/.pi/agent/extensions/pi-tokenmaxx"
  # Optional custom binary override if `ccstat` is not in PATH / ~/.cargo/bin / ~/.local/bin:
  export CCSTAT_BIN="$HOME/.cargo/bin/ccstat"
  ```
- **Windows (`PowerShell`):**
  ```powershell
  # Copy into Pi's user extensions directory (or pass New-Item -ItemType SymbolicLink with Developer Mode):
  Copy-Item -Recurse C:\path\to\token-stats\integrations\pi-tokenmaxx "$env:USERPROFILE\.pi\agent\extensions\pi-tokenmaxx"
  # Optional custom binary override:
  setx CCSTAT_BIN "$env:USERPROFILE\.cargo\bin\ccstat.exe"
  ```

### Verify Live Load in Pi

```bash
# Quick temporary load test:
pi --no-session -e /path/to/token-stats/integrations/pi-tokenmaxx/index.ts

# Or verify registered user package without -e:
pi list
```

## Development Checks

```bash
cd integrations/pi-tokenmaxx
tsc --noEmit -p tsconfig.json
bun test ./test/pi-tokenmaxx.test.ts
```
