# T3 Code Integration (`ccstat mcp` & Tokenmaxx Kickoffs)

Connect `ccstat` to **T3 Code** so orchestrator threads can inspect live subscription quotas and active 5-hour spend directly over MCP (`ccstat mcp`), and schedule or webhook-trigger higher-tier / fast-mode project kickoffs when quota windows are about to expire unused.

## 1. Install `ccstat`

Ensure `ccstat` is on `PATH` (for example `~/.cargo/bin/ccstat`):

```bash
cd /Users/taylor/Documents/Projects/03-tools/token-stats
cargo install --path .
ccstat mcp --help
```

## 2. Register `ccstat mcp` in T3 Code

In a T3 Code thread, you can ask your orchestrator agent to register it via `t3_mcp_server_update`, or add it under **Settings → MCP Servers** using [`mcp-config.example.json`](./mcp-config.example.json):

```json
{
  "mcpServers": {
    "ccstat": {
      "command": "ccstat",
      "args": ["mcp"],
      "env": {
        "RUST_LOG": "warn"
      }
    }
  }
}
```

> `ccstat mcp` routes all tracing output exclusively to `stderr` so `stdout` carries clean newline-delimited JSON-RPC 2.0 frames.

### Available MCP Tools

| Tool | Parameters | Purpose |
| --- | --- | --- |
| `ccstat_quota` | `provider?: "all" \| "codex" \| "antigravity" \| "zai" \| "cliproxy" \| "claude"`, `no_cache?: boolean` | Full `QuotaSnapshot` with remaining percentages, reset countdowns, credits, and pacing states |
| `ccstat_alerts` | `provider?: ...`, `no_cache?: boolean`, `deduplicate?: boolean` | Actionable tokenmaxx alerts (`PushHard`, `UpgradeTier`, `Throttle`, `Exhausted`); optional cooldown deduplication |
| `ccstat_usage_summary` | `days?: 1..365`, `provider?: "all" \| "claude" \| "codex"` | Compact daily spend, top models, and active 5-hour billing block summary |

## 3. Automated Kickoffs (Scheduled Task or Webhook)

### Option A — T3 Code Scheduled Task (`schedule_task`)

Schedule a periodic check (e.g. every 30 minutes) using [`kickoff-prompt.example.md`](./kickoff-prompt.example.md):

- `schedule`: `{ "type": "interval", "everyMs": 1800000 }`
- The scheduled prompt calls `ccstat_quota` and `ccstat_alerts` (`deduplicate: true`) and launches or upgrades queued work only when actionable surplus exists (`push_hard` or `upgrade_tier`).

### Option B — Webhook-Triggered Kickoff (`ccstat` Alert Webhook → T3 Webhook)

1. Create a T3 Code webhook scheduled task (`schedule: { type: "webhook" }`) scoped to your target project with a safe filter (for example `[{ path: "body.event", op: "equals", value: "ccstat.quota.alerts" }]`).
2. Add the returned webhook URL (and optional secret env var) to `~/.config/ccstat/config.toml`:

   ```toml
   [quota.alerts]
   cooldown_secs = 1800
   webhook_url = "https://your-t3-connect-host/webhooks/<token>"
   webhook_secret_env = "T3_TOKENMAXX_WEBHOOK_SECRET"
   ```

3. Trigger evaluation via `ccstat quota --alerts-only --json` (or `ccstat quota --watch --interval 300 --alerts-only`) so newly escalated `PushHard` / `UpgradeTier` / `Throttle` alerts POST structured `WebhookAlertPayload` JSON to T3 Code.

## 4. Safety Guardrails

- **Explicit opt-in targets only**: Never allow autonomous kickoff prompts to push branches, merge PRs, or edit unapproved repositories without explicit user rules or backlog labels.
- **Respect cooldowns**: Keep `cooldown_secs = 1800` (30m) and use `deduplicate: true` in automated triggers so repeated polls don't spawn duplicate threads.
- **No secret leakage**: Never inline raw tokens in prompts or T3 task descriptions; rely on environment variables (`ZAI_API_KEY`, `T3_TOKENMAXX_WEBHOOK_SECRET`, etc.) and `#[serde(skip_serializing)]` / `redact_secrets` in `ccstat`.
