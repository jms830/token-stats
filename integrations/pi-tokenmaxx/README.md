# `pi-tokenmaxx`

Pi Coding Agent TypeScript extension for `ccstat quota` — giving Pi interactive users, subagents, and routing extensions zero-token visibility into live subscription headroom, reset timers, and tokenmaxx recommendations.

All quota collection, pacing math, caching, and alert state stay inside the `ccstat` CLI. This extension is a thin TypeScript client consuming `ccstat quota --json`, `ccstat quota --alerts-only --json`, and `ccstat quota --statusline`.

## Features

1. **`/quota` Interactive Command**
   - `/quota` — show full multi-provider buckets, progress bars, reset countdowns, and tier/fast-mode kickoff recommendations.
   - `/quota zai --fresh` — filter to a single provider (`codex`, `antigravity`, `zai`, `cliproxy`, `claude`, `all`) and bypass cache.
   - `/quota --alerts` — show newly triggered/active tokenmaxx alerts only.
2. **`get_quota_status` Agent Tool**
   - Lets Pi agents and orchestrator routers inspect remaining capacity, reset windows, and `recommended_action` (`push_flagship_fast`, `upgrade_tier`, `maintain`, `downgrade_tier`, `switch_provider`) cleanly before deciding whether to run a higher-tier model or fast mode.
3. **Throttled Status Bar Readout (`tokenmaxx-quota`)**
   - Refreshes asynchronously in the background on `session_start` and `turn_end` with a minimum cooldown (`45s` default) and bounded timeout (`3.5s`) so Pi turns never block even if upstream providers are slow or offline.

## Installation / Linking in Pi

Ensure `ccstat` is installed on your `PATH` (or set `CCSTAT_BIN=/path/to/ccstat`):

```bash
cd /Users/taylor/Documents/Projects/03-tools/token-stats
cargo install --path .
ln -s /Users/taylor/Documents/Projects/03-tools/token-stats/integrations/pi-tokenmaxx ~/.pi/agent/extensions/pi-tokenmaxx
```

(Alternatively, point your Pi settings/profile at `/Users/taylor/Documents/Projects/03-tools/token-stats/integrations/pi-tokenmaxx/index.ts`, or copy the directory into `~/.pi/agent/extensions/pi-tokenmaxx`.)

## Verification

```bash
cd integrations/pi-tokenmaxx
npm run typecheck   # runs tsc --noEmit -p tsconfig.json
npm test            # runs bun test ./test/pi-tokenmaxx.test.ts
```
