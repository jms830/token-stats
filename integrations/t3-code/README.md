# T3 Code Integration (`ccstat serve`, `ccstat mcp` UI App & Tokenmaxx Kickoffs)

Connect `ccstat` to **T3 Code** (`0.1.15-nightly+` for native HTTP quota sources, plus `0.1.5+` for MCP Apps & webhooks) across all three verified T3 Code surfaces:

1. **Native Usage Display (`ccstat serve` → `usageLimitSources` `kind: "http"`)**: Feeds live normalized quota windows across **Codex, Antigravity (Gemini + 3P), Z.ai, CLIProxyAPI, and Claude** straight into T3 Code Nightly's built-in **Usage Dialog** and **Thread Details Usage Panel** (`threadDetailsUsageEnabled: true`).
2. **Interactive In-Thread Dashboard (`ccstat mcp` → `ui://ccstat/quota`)**: Attaches `_meta.ui.resourceUri` (`ui://ccstat/quota`, `text/html;profile=mcp-app`) to `ccstat_quota` and `ccstat_alerts` so T3 Code renders an interactive theme-matched HTML widget with progress bars, surplus alerts, a copyable kickoff prompt, and a one-click `t3code://new?...` draft launcher.
3. **Scheduled / Webhook Tokenmaxx Alerts (`t3-tokenmaxx-alert.mjs`)**: Fires deduplicated alerts to T3 Code's verified webhook endpoint (`POST http://127.0.0.1:3773/api/hooks/<taskId>/<token>` locally or `${relayUrl}/v1/hooks/<tunnel>/<taskId>/<token>` over T3 Connect) and optional click-to-open macOS notifications.

---

## 1. Install `ccstat` (macOS, Linux, Windows)

### macOS & Linux (`zsh` / `bash`)
```bash
cd /path/to/token-stats
cargo install --path .
ccstat serve --help
```

### Windows (`PowerShell`)
```powershell
Set-Location C:\path\to\token-stats
cargo install --path .
ccstat serve --help
```

> `ccstat mcp` and `ccstat serve` write all tracing output to `stderr`, keeping MCP `stdout` clean across all operating systems.

---

## 2. Native Usage UI in T3 Code Nightly (`ccstat serve`)

Start the loopback HTTP quota server:

- **macOS (`zsh` / optional `launchd`):**
  ```bash
  # Foreground:
  ccstat serve --bind 127.0.0.1:8787
  # Background LaunchAgent template:
  # cp integrations/t3-code/ccstat-serve.launchd.plist.example ~/Library/LaunchAgents/dev.ccstat.serve.plist
  # launchctl load -w ~/Library/LaunchAgents/dev.ccstat.serve.plist
  ```
- **Linux (`bash` / `systemd --user`):**
  ```bash
  ccstat serve --bind 127.0.0.1:8787 --alert-interval 300
  ```
- **Windows (`PowerShell`):**
  ```powershell
  # Optional Bearer auth:
  $env:CCSTAT_SERVE_TOKEN = "your-loopback-token"
  ccstat serve --bind 127.0.0.1:8787 --alert-interval 300
  # Or start detached:
  Start-Process -WindowStyle Hidden ccstat -ArgumentList "serve","--bind","127.0.0.1:8787"
  ```

Endpoints exposed:
- `GET /health` → `{"status":"ok","schema_version":1}` (unauthenticated)
- `GET /v1/quota-accounts` → T3 Code Nightly `HttpQuotaResponse` (`{ version: 1, accounts: [...] }`, tagging urgent windows with `[PUSH! · tokenmaxx]`, `[UPGRADE]`, etc., and setting `providerInstanceId` via `[quota.t3code.provider_instance_map]`)
- `GET /v1/quota` → Full normalized `QuotaSnapshot`
- `GET /v1/alerts?deduplicate=1` → Actionable `TokenmaxxAlert` list

Add [`usage-limit-source.example.json`](./usage-limit-source.example.json) in **Settings → Providers → Usage Limit Sources** (requires T3 Code Nightly `0.1.15+`; Beta `0.1.5` does not support `kind: "http"` sources):

```json
{
  "usageLimitSources": {
    "ccstat-tokenmaxx": {
      "kind": "http",
      "label": "ccstat Tokenmaxx (All Providers)",
      "url": "http://127.0.0.1:8787/v1/quota-accounts",
      "managementKey": "",
      "enabled": true
    }
  },
  "threadDetailsUsageEnabled": true
}
```

> If you set `CCSTAT_SERVE_TOKEN` in the server environment, store the same token in `managementKey` via T3 Code's Providers settings (`t3-code` validates Bearer auth on all `/v1/*` routes).

---

## 3. MCP Server & Interactive MCP App (`ccstat mcp`)

In T3 Code, register MCP servers **only** through T3's `t3_mcp_server_update` tool. Ask any T3 thread (or your orchestrator) to run it. Do not edit T3's `settings.json` by hand for MCP servers. The arguments are:

```text
t3_mcp_server_update
  name:   ccstat
  server: { enabled: true, command: "ccstat", args: ["mcp"], env: { RUST_LOG: "warn" } }
```

`ccstat mcp` needs no API-key environment variables. It reads the same ccstat config file and credentials as the CLI. If `ccstat` is not on the `PATH` T3 launches with, use the absolute path (for example `~/.cargo/bin/ccstat`).

For **other** MCP clients that read a JSON `mcpServers` file (Claude Code, Cursor, etc.), [`mcp-config.example.json`](./mcp-config.example.json) holds the same server definition.

When a Claude-driver thread invokes `ccstat_quota` or `ccstat_alerts`, T3 Code reads `ui://ccstat/quota` (`text/html;profile=mcp-app`) and renders an inline themed dashboard with live reset timers and a **Launch Flagship Draft** (`t3code://new?...`) button.

---

## 4. Automated Tokenmaxx Kickoffs (Scheduled Task / Webhook / Deep Link)

### Option A — Interval Scheduled Task (`schedule_task`)
Create a periodic task (`{ "type": "interval", "everyMs": 1800000 }`) using [`kickoff-prompt.example.md`](./kickoff-prompt.example.md) pinned to your target flagship `modelSelection`.

### Option B — Verified T3 Webhook Trigger (`POST /api/hooks/<taskId>/<token>`)
1. Create a T3 Code webhook scheduled task (`schedule: { type: "webhook" }`) with:
   - `filters`: `[{ path: "body.event", op: "equals", value: "ccstat.quota.alerts" }]`
   - `dedupe`: `{ coalesceKey: "{{body.alert_id}}" }`
   - Copy the returned webhook URL (only returned at creation time or visible in **Settings → Scheduled tasks**):
     - Local T3 server: `http://127.0.0.1:3773/api/hooks/<taskId>/<token>`
     - T3 Connect relay: `${relayUrl}/v1/hooks/<tunnel>/<taskId>/<token>`
2. Trigger directly from `t3-tokenmaxx-alert.mjs` (uses independent cooldown state `~/.cache/ccstat/t3-tokenmaxx-alerts.json`, signs `X-Tokenmaxx-Signature` if `T3_TOKENMAXX_WEBHOOK_SECRET` is set, and optionally fires a click-to-open macOS notification):

- **macOS / Linux:**
```bash
node ./integrations/t3-code/bin/t3-tokenmaxx-alert.mjs \
  --webhook-url "http://127.0.0.1:3773/api/hooks/<taskId>/<token>" \
  --notify-os
```
- **Windows (PowerShell):**
```powershell
$env:T3_TOKENMAXX_WEBHOOK_SECRET = "optional-hmac-secret"
node .\integrations\t3-code\bin\t3-tokenmaxx-alert.mjs --webhook-url "http://127.0.0.1:3773/api/hooks/<taskId>/<token>"
```

Or run `ccstat serve --bind 127.0.0.1:8787 --alert-interval 300` with `[quota.alerts] webhook_url = "..."` in your OS `ccstat` config file (`~/Library/Application Support/ccstat/config.toml` on macOS, `~/.config/ccstat/config.toml` on Linux, `%APPDATA%\ccstat\config.toml` on Windows) to evaluate and dispatch webhooks automatically alongside the HTTP usage source.

## Safety Guardrails
- **Explicit opt-in targets only**: Never allow autonomous kickoff prompts to push branches, merge PRs, or edit unapproved repositories.
- **No secret leakage**: Bearer/webhook/API keys stay in env vars or T3's secret storage and are never printed in alerts or UI HTML.
