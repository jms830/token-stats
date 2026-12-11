# Plan: Quota Tracking, Tokenmaxx Pacing & Ecosystem Integrations

> Source PRD: `tayiorbeii/token-stats#1` (https://github.com/tayiorbeii/token-stats/issues/1)
> Child Sub-Issues: `#2` (Phase 1), `#3` (Phase 2), `#4` (Phase 3), `#5` (Phase 4), `#6` (Phase 5), `#7` (Phase 6), `#8` (Phase 7), `#9` (Phase 8)

## Architectural decisions

Durable decisions that apply across all phases:

- **Core Engine Ownership**: `ccstat` owns quota collection, time-window normalization, tokenmaxx pacing calculations, alert deduplication, and snapshot caching. External tools (Herdr / Herdr Desktop, Pi Coding Agent, T3 Code) are thin readers/notifiers consuming `ccstat`'s JSON, statusline, and MCP interfaces rather than reimplementing quota or pacing logic.
- **CLI Surface**:
  - `ccstat quota [--provider <all|codex|antigravity|zai|cliproxy|claude>] [--json] [--statusline] [--alerts-only] [--watch] [--interval <secs>] [--no-cache] [--config <path>]`
  - `ccstat mcp` (stdio JSON-RPC MCP server)
- **Normalized Data Models**:
  - `QuotaSnapshot`: `{ generated_at, stale_after_secs, buckets: Vec<QuotaBucket>, alerts: Vec<TokenmaxxAlert>, provider_errors: Vec<ProviderQuotaError> }`
  - `QuotaBucket`: `{ id, provider, account, group, window_label, window_minutes, used_pct, remaining_pct, resets_at, resets_in_secs, credits_balance, plan_type, source, fetched_at, pacing: PacingMetrics }`
  - `PacingMetrics`: `{ time_elapsed_pct, time_remaining_pct, surplus_pct, burn_multiplier_needed, state: PacingState, recommendation, suggested_action: SuggestedAction }`
  - `PacingState`: `PushHard | UpgradeTier | OnPace | Throttle | Exhausted | Stale | Unknown`
  - `SuggestedAction`: `PushFlagshipFast | UpgradeTier | Maintain | DowngradeTier | SwitchProvider`
  - `TokenmaxxAlert`: `{ alert_id, bucket_id, provider, account, window_label, state, suggested_action, headline, detail, remaining_pct, resets_at, emitted_at }`
- **Pacing / Tokenmaxx Math & Default Thresholds**:
  - `window_start = resets_at - window_minutes`
  - `time_elapsed_pct = clamp((now - window_start) / window_duration * 100, 0, 100)`
  - `time_remaining_pct = 100.0 - time_elapsed_pct`
  - `surplus_pct = time_elapsed_pct - used_pct` (positive means under-spent headroom relative to elapsed window time)
  - `burn_multiplier_needed = remaining_pct / max(time_remaining_pct, 1.0)`
  - Classification precedence (configurable in user config):
    1. `Exhausted`: `remaining_pct <= 2.0`
    2. `Throttle`: `used_pct >= 85.0 && time_remaining_pct >= 25.0`
    3. `PushHard`: `(time_remaining_pct <= 25.0 && remaining_pct >= 40.0) || (time_elapsed_pct >= 50.0 && burn_multiplier_needed >= 2.0 && remaining_pct >= 30.0)`
    4. `UpgradeTier`: `surplus_pct >= 20.0 && time_elapsed_pct >= 30.0 && remaining_pct >= 35.0`
    5. `OnPace`: otherwise (or `Stale` / `Unknown` when telemetry/reset bounds are absent or expired)
- **Provider Contracts**:
  - **Codex (local, zero-network)**: Parse latest `token_count` event's `rate_limits` (`primary` / `secondary` `used_percent`, `window_minutes`, `resets_at`, `credits.balance`, `plan_type`) from local Codex session telemetry.
  - **Antigravity (Gemini & 3P)**: Invoke Antigravity CLI usage JSON mode (`agy usage --json`, configurable executable path & bounded timeout) and map `command.data.groups[].buckets[]` (`remaining_fraction`, `reset_time`, `window`, group/model metadata).
  - **Z.ai Coding Plan**: Query `GET https://api.z.ai/api/monitor/usage/quota/limit` (configurable BigModel China endpoint override) with `Authorization: Bearer <key>` resolved from config or `ZAI_API_KEY` / `ZAI_GLM47_KEY`, mapping `data.limits[]` (`type`, `unit`, `number`, `usage`, `currentValue`, `remaining`, `percentage`, `nextResetTime` epoch ms) and `data.level`.
  - **CLIProxyAPI Hub & Direct Claude Fallback**: Query configured CLIProxyAPI v8/v0 management APIs (`auth-files` + `api-call` proxy with Bearer/`X-Management-Key`), support opt-in read-only hub import from local T3 Code settings, and support optional direct Claude OAuth `/api/oauth/usage` with offline 5-hour billing-block fallback.
- **Caching, Alert State & Credential Hygiene**:
  - Snapshot cache at user cache directory (`~/.cache/ccstat/quota-snapshot.json`, default 60s TTL) so UI pollers respond instantaneously without hammering upstream APIs.
  - Alert state at `~/.cache/ccstat/quota-alerts-state.json` (default 30m cooldown per bucket + state; immediate re-fire on state escalation or window reset).
  - User config at `~/.config/ccstat/config.toml`; credentials, keys, and tokens are never serialized into `QuotaSnapshot`, CLI output, or error messages.

---

## Phase 1: Quota Core Model, Tokenmaxx Pacing Engine, Cache & Codex Local Quota CLI

**User stories**: #1, #2, #7, #8, #9, #10, #11, #12, #23, #24 (GitHub `#2`)

### What to build

Deliver the first end-to-end tracer bullet across the workspace: normalized quota types, deterministic tokenmaxx pacing engine, snapshot cache + config loader, local Codex session `rate_limits` ingestion, and the `ccstat quota` subcommand supporting styled TTY / plain ASCII tables, `--json`, and `--statusline`. Running `ccstat quota` offline immediately surfaces real Codex rate-limit windows, credit balance, reset countdown, surplus headroom, and recommended actions.

### Acceptance criteria

- [ ] Normalized `QuotaSnapshot`, `QuotaBucket`, `PacingMetrics`, `PacingState`, `SuggestedAction`, and `ProviderQuotaError` schemas implemented and serialized cleanly
- [ ] Pure pacing engine passes table-driven boundary tests for `PushHard`, `UpgradeTier`, `OnPace`, `Throttle`, `Exhausted`, `Stale`, and `Unknown`
- [ ] Codex local adapter extracts latest `rate_limits` (`primary`, `secondary`, `credits.balance`, `plan_type`) from local rollout logs without network calls
- [ ] Snapshot cache enforces configurable TTL, bypasses on `--no-cache`, and serves cached reads for `--statusline` and `--json`
- [ ] `ccstat quota`, `ccstat quota --json`, and `ccstat quota --statusline` work end-to-end and pass workspace tests and clippy cleanly

---

## Phase 2: Antigravity (Gemini & 3P) Quota Adapter

**User stories**: #1, #3, #7, #8, #9, #10, #11, #12, #23 (GitHub `#3`)

### What to Build

Add the Antigravity CLI quota adapter (`agy usage --json`) and wire it into the multi-provider quota collector and `--provider antigravity` filter. Parses Gemini Models and Claude/GPT third-party (`3p`) weekly and 5-hour buckets into normalized `QuotaBucket` records, computes pacing and surplus recommendations, and isolates missing binaries or subprocess timeouts into `provider_errors` without disrupting Codex or other sources.

### Acceptance criteria

- [ ] Antigravity adapter parses captured JSON payloads (including buckets without `reset_time`) into normalized `QuotaBucket` items
- [ ] Configurable CLI path and bounded subprocess timeout prevent hangs and report clean `ProviderQuotaError` records when unavailable
- [ ] `--provider antigravity` and default `--provider all` render Antigravity Gemini & 3P buckets across table, `--json`, and `--statusline`
- [ ] Fixture-driven tests cover parsing, `5h`/`weekly` duration mapping, missing timestamps, and timeout/error isolation

---

## Phase 3: Z.ai Coding Plan Quota Adapter

**User stories**: #1, #4, #7, #8, #9, #10, #11, #12, #23 (GitHub `#4`)

### What to build

Add the Z.ai Coding Plan quota provider adapter end-to-end (`--provider zai` and `--provider all`), authenticating via user config or `ZAI_API_KEY` / `ZAI_GLM47_KEY` against the Z.ai usage monitoring endpoint (or BigModel CN override). Maps `CREDIT_LIMIT` and `TOKENS_LIMIT` windows and epoch-millisecond reset timestamps into `QuotaBucket` records, runs pacing analysis, and guarantees full credential redaction.

### Acceptance criteria

- [ ] Z.ai adapter parses `CREDIT_LIMIT` and `TOKENS_LIMIT` payloads (5-hour and weekly windows, `nextResetTime` epoch ms, `data.level`) verified against a mock HTTP server
- [ ] Missing credentials skip or emit non-fatal `ProviderQuotaError` entries without failing other providers
- [ ] Serialized snapshots, errors, and logs never expose raw API keys (verified by redaction tests)
- [ ] `--provider zai` works across table, `--json`, and `--statusline` modes

---

## Phase 4: CLIProxyAPI Hub & Direct Claude Quota Adapters

**User stories**: #1, #5, #6, #7, #8, #9, #10, #11, #12, #23 (GitHub `#5`)

### What to build

Add multi-account CLIProxyAPI management hub support (`--provider cliproxy`) and direct Claude quota fallback (`--provider claude`). Queries configured CLIProxyAPI v8/v0 management APIs to enumerate OAuth accounts and fetch per-account quotas (with optional opt-in read-only import of enabled hub metadata from local T3 Code settings), and falls back to optional direct Claude OAuth usage endpoints or local 5-hour billing-block estimates when proxy hubs are unreachable.

### Acceptance criteria

- [ ] CLIProxyAPI adapter discovers pooled OAuth credentials and fetches multi-account quota windows against mocked v8/v0 management endpoints
- [ ] Opt-in read-only discovery from local T3 Code `usageLimitSources` works without mutating T3 files or leaking management keys
- [ ] Direct Claude OAuth and offline 5-hour billing-block fallback produce normalized `QuotaBucket` entries clearly tagged by `source`
- [ ] Per-hub and per-account timeouts/failures isolate into `provider_errors` while keeping healthy accounts visible

---

## Phase 5: Tokenmaxx Alert Engine, Cooldown Deduplication, Webhook Dispatch & Live Watch Mode

**User stories**: #8, #9, #11, #13, #14, #15, #24 (GitHub `#6`)

### What to build

Build stateful tokenmaxx alert generation, cooldown and escalation deduplication, `--alerts-only`, `--watch` live refresh mode, and optional webhook delivery. Suppresses duplicate notifications during cooldown windows while firing immediately on urgency escalation or reset rollover, and dispatches structured alert payloads when configured.

### Acceptance criteria

- [ ] Alert state persistence enforces configurable cooldown per bucket/state and triggers immediate emission on urgency escalation or new reset windows
- [ ] `ccstat quota --alerts-only` and `--alerts-only --json` emit only newly triggered actionable alerts
- [ ] `ccstat quota --watch --interval <secs>` smoothly refreshes terminal quota views until interrupted
- [ ] Optional alert webhook POSTs structured `TokenmaxxAlert` JSON payloads (verified against mock HTTP endpoint)

---

## Phase 6: Herdr & Herdr Desktop Plugin (Tab-Bar Widget, Popup Dashboard & Notifications)

**User stories**: #12, #14, #16, #17, #18, #24 (GitHub `#7`)

### What to build

Ship a linkable/installable Herdr plugin (`herdr-tokenmaxx`) integrating `ccstat quota` into both **Herdr** and **Herdr Desktop**: a `tab_bar_right` command snippet consuming `ccstat quota --statusline`, an interactive popup dashboard pane displaying full provider windows and tier/fast-mode recommendations, and an alert action/poller invoking `herdr notification show` whenever new tokenmaxx alerts fire.

### Acceptance criteria

- [ ] Herdr plugin manifest, popup dashboard command, alert notification runner, and `tab_bar_right` config snippet are complete and documented
- [ ] Popup dashboard and alert-to-notification formatter consume `ccstat quota --json` and `--alerts-only --json` cleanly without duplicating pacing formulas
- [ ] Automated tests verify popup layout and `herdr notification show` argument generation under active alerts and quiet states

---

## Phase 7: Pi Coding Agent Extension (`/quota` Command, Agent Tool & Status Readout)

**User stories**: #11, #12, #19, #20, #23 (GitHub `#8`)

### What to build

Create a Pi Coding Agent TypeScript extension exposing a `/quota` command for human inspection, a `get_quota_status` tool so Pi agents/routers can pick flagship vs. fast vs. budget models using live quota headroom, and a throttled status bar readout powered by cached `ccstat quota --json` / `--statusline`.

### Acceptance criteria

- [ ] Pi TypeScript extension registers `/quota`, `get_quota_status`, and status bar updates with bounded timeouts and clean error handling if `ccstat` is absent
- [ ] Typecheck and unit tests (with mocked `ccstat` subprocess output) verify JSON parsing, tool responses, and formatted `/quota` output
- [ ] Install/link documentation covers `~/.pi/agent/extensions/` usage

---

## Phase 8: T3 Code MCP Server Tools & Scheduled/Webhook Project Kickoff Integration

**User stories**: #11, #15, #21, #22, #23 (GitHub `#9`)

### What to build

Implement `ccstat mcp` (stdio JSON-RPC server in `ccstat-mcp`) exposing `ccstat_quota`, `ccstat_alerts`, and `ccstat_usage_summary` tools, and ship T3 Code setup documentation plus scheduled-task / webhook kickoff recipes so T3 Code agents can check remaining quotas and kick off queued project work in higher-tier or fast mode before limits expire.

### Acceptance criteria

- [ ] `ccstat mcp` completes standard MCP stdio JSON-RPC `initialize`, `tools/list`, and `tools/call` round-trips over stdin/stdout
- [ ] `ccstat_quota`, `ccstat_alerts`, and `ccstat_usage_summary` return structured JSON tool results and proper error codes for invalid inputs
- [ ] Integration tests verify end-to-end MCP stdio protocol handling
- [ ] T3 Code MCP registration and scheduled/webhook project-kickoff workflow recipes are documented with safe opt-in guardrails
