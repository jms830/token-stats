# Progress

## Status
All 8 Slices (`#2`–`#9`) Complete — Quota & Tokenmaxx PRD (`#1`) Finished

## Completed Work

### Phase 0: WIP Stabilization
- [x] Consolidated `ModelTier` into `crates/ccstat-core/src/tier.rs`
- [x] Removed duplicate `ModelTier` fallback and fixed Unicode/ANSI/width/collapse bugs in `crates/ccstat-terminal/src/output.rs`
- [x] Fixed `claude-4.5-sonnet`, `claude-sonnet-4-5*`, and `claude-sonnet-4.5` rates in `crates/ccstat-pricing/embedded/pricing.json`
- [x] Wired `month_filter` into `CommandType::Yearly` watch mode and isolated `live_monitor::tests` fixture
- [x] Added `~/.t3/claude-cliproxyapi` auto-discovery in `crates/ccstat-provider-claude/src/data_loader.rs`

### Slice 1 (`#2`): Quota Core Model, Tokenmaxx Pacing Engine, Cache & Codex Local Quota CLI
- [x] Created `crates/ccstat-quota` crate with normalized `QuotaSnapshot`, `QuotaBucket`, `PacingMetrics`, `PacingState`, `SuggestedAction`, `TokenmaxxAlert`, and `ProviderQuotaError` schemas (`QUOTA_SCHEMA_VERSION = 1`)
- [x] Implemented deterministic tokenmaxx pacing engine (`compute_pacing`, `build_alerts`) with configurable `PacingThresholds`
- [x] Implemented TOML `QuotaConfig` loader (`~/.config/ccstat/config.toml`) and atomic `QuotaCache` (`~/.cache/ccstat/quota-snapshot.json`)
- [x] Implemented offline `CodexQuotaProvider` extracting latest `rate_limits` (`primary`, `secondary`, `credits.balance`, `plan_type`) from Codex session rollouts
- [x] Added `crates/ccstat-terminal/src/quota_output.rs` (`format_quota_table`, `format_quota_statusline`, `format_quota_alerts_*`, `format_quota_json`)
- [x] Wired `ccstat quota` (`--provider`, `--statusline`, `--alerts-only`, `--no-cache`, `--config`, `--json`) into `src/cli.rs` and `src/main.rs`

### Slice 2 (`#3`): Antigravity (Gemini & 3P) Quota Adapter
- [x] Added `AntigravityQuotaConfig` (`enabled`, `binary_path`, `timeout_secs`) to `QuotaConfig` in `crates/ccstat-quota/src/config.rs` and re-exported in `crates/ccstat-quota/src/lib.rs`
- [x] Implemented `AntigravityQuotaProvider` (`agy usage --json`) in `crates/ccstat-quota/src/providers/antigravity.rs` with bounded `tokio::time::timeout` + `.kill_on_drop(true)`, binary discovery (`binary_path` -> `CCSTAT_AGY_BIN` -> `PATH` -> `~/.local/bin/agy`), sanitized non-zero stderr errors, and `5h`/`weekly` window duration mapping
- [x] Wired `AntigravityQuotaProvider` into `QuotaEngine::with_default_providers` (`crates/ccstat-quota/src/providers/mod.rs`, `crates/ccstat-quota/src/engine.rs`)
- [x] Added compact statusline group labels (`agy/gemini`, `agy/3p`) and table/JSON/statusline tests in `crates/ccstat-terminal/src/quota_output.rs`

### Slice 3 (`#4`): Z.ai Coding Plan Quota Adapter
- [x] Added `reqwest` workspace dependency to `crates/ccstat-quota/Cargo.toml` and `ZaiQuotaConfig` (`enabled`, `base_url`, `api_key_env`, redacted `api_key`, `organization`, `project`, `timeout_secs`) to `crates/ccstat-quota/src/config.rs` + `crates/ccstat-quota/src/lib.rs`
- [x] Implemented `ZaiQuotaProvider` in `crates/ccstat-quota/src/providers/zai.rs` querying `/api/monitor/usage/quota/limit` (`api.z.ai` default or BigModel CN override), resolving `api_key_env` > inline `api_key` > `ZAI_API_KEY` > `ZAI_GLM47_KEY`, mapping `CREDIT_LIMIT`/`TOKENS_LIMIT`/`TIME_LIMIT` windows and epoch-ms resets, and redacting raw secrets & Bearer tokens in `Debug`, serialization, and error messages
- [x] Wired `ZaiQuotaProvider` into `QuotaEngine::with_default_providers` (`crates/ccstat-quota/src/providers/mod.rs`, `crates/ccstat-quota/src/engine.rs`)
- [x] Added `zai/tools` statusline label and Z.ai table/JSON/statusline tests in `crates/ccstat-terminal/src/quota_output.rs`

### Slice 4 (`#5`): CLIProxyAPI Hub & Direct Claude Quota Adapters
- [x] Added `ProviderFetchOutcome` and `QuotaProvider::fetch_with_errors` in `crates/ccstat-quota/src/provider.rs` + `crates/ccstat-quota/src/engine.rs` for multi-hub and multi-account partial-failure isolation
- [x] Added `CliproxyHubConfig`, `CliproxyQuotaConfig` (`import_t3_settings` opt-in), and `ClaudeQuotaConfig` (`use_oauth_api`, `fallback_local_blocks`, redacted credentials) to `crates/ccstat-quota/src/config.rs` + `crates/ccstat-quota/src/lib.rs`
- [x] Implemented `ClaudeQuotaProvider` in `crates/ccstat-quota/src/providers/claude.rs` supporting `/api/oauth/usage` (`five_hour`, `seven_day`, `seven_day_sonnet`, `seven_day_opus`, `extra_usage`) and offline 5-hour local billing-block estimation fallback
- [x] Implemented `CliproxyQuotaProvider` in `crates/ccstat-quota/src/providers/cliproxy.rs` supporting v0/v8 `/management/auth-files` + `/management/api-call`, opt-in read-only T3 `usageLimitSources` discovery with masked placeholder detection, multi-hub/multi-account error isolation, and secret redaction
- [x] Added `claude/est` and `cpa:<account>` statusline labels and tests in `crates/ccstat-terminal/src/quota_output.rs`

### Slice 5 (`#6`): Tokenmaxx Alert Engine, Cooldown Deduplication, Webhook Dispatch & Live Watch Mode
- [x] Added `AlertConfig` (`cooldown_secs = 1800`, `state_path`, `webhook_url`, `webhook_secret_env`, redacted `webhook_secret`, `webhook_timeout_secs`) and `resolved_alert_state_path()` (`~/.cache/ccstat/quota-alerts-state.json`) in `crates/ccstat-quota/src/config.rs` + `crates/ccstat-quota/src/lib.rs`
- [x] Implemented `AlertStore`, `AlertStateFile`, `AlertBucketRecord`, `WebhookAlertPayload`, and `dispatch_alert_webhook` in `crates/ccstat-quota/src/alerts.rs` with atomic state persistence, cooldown deduplication, urgency escalation & window-reset rollover bypass, recovery reset, and redacted webhook POST delivery
- [x] Added `QuotaEngine::collect_alerts`, `collect_alerts_at`, and `dispatch_new_alerts_for_snapshot` in `crates/ccstat-quota/src/engine.rs`
- [x] Added `format_quota_watch_frame` in `crates/ccstat-terminal/src/quota_output.rs`, `--no-cooldown`/`--no-webhook` flags in `src/cli.rs`, and `--watch --interval` Ctrl+C loop + `--alerts-only` deduplicated dispatch in `src/main.rs`

### Slice 6 (`#7`): Herdr & Herdr Desktop Plugin (`herdr-tokenmaxx`)
- [x] Created linkable Herdr plugin manifest at `integrations/herdr-tokenmaxx/herdr-plugin.toml` (`id = "ccstat.tokenmaxx"`, popup `dashboard` pane, `dashboard` / `check-alerts` / `notify-summary` actions)
- [x] Implemented zero-dependency ESM helper & CLI at `integrations/herdr-tokenmaxx/lib/tokenmaxx.mjs` and `integrations/herdr-tokenmaxx/bin/herdr-tokenmaxx.mjs` consuming `ccstat quota --statusline`, `--json`, and `--alerts-only --json` and dispatching `herdr notification show` alerts for Herdr & Herdr Desktop
- [x] Added `tab_bar_right` & keybinding example config (`config.example.toml`), link/install `README.md`, and `node --test` unit + mocked-subprocess suite (`test/tokenmaxx.test.mjs`)

### Slice 7 (`#8`): Pi Coding Agent Extension (`pi-tokenmaxx`)
- [x] Created strict TypeScript Pi extension package at `integrations/pi-tokenmaxx/` (`package.json`, `tsconfig.json`, `types/ambient.d.ts`, `index.ts`, `lib/quota.ts`, `README.md`) exporting `default` and `activate` registration functions
- [x] Implemented `/quota` command (provider filter, `--fresh`, `--alerts`, argument completions), `get_quota_status` agent tool (structured JSON snapshot + `recommended_action` for model selection without LLM token spend), and non-blocking throttled status readout (`tokenmaxx-quota` on `session_start`/`turn_end`) with missing-binary fallback
- [x] Added unit + real fake-CLI subprocess tests in `integrations/pi-tokenmaxx/test/pi-tokenmaxx.test.ts` verified with `tsc --noEmit` and `bun test`

### Slice 8 (`#9`): T3 Code MCP Server Tools & Scheduled/Webhook Project Kickoff Integration
- [x] Promoted `crates/ccstat-mcp` (`src/server.rs`, `src/usage.rs`, `src/lib.rs`) into a working stdio JSON-RPC 2.0 MCP server (`initialize`, `ping`, `tools/list`, `tools/call`) exposing `ccstat_quota`, `ccstat_alerts`, and `ccstat_usage_summary` with strict schema validation and `-32700`/`-32601`/`-32602` error handling
- [x] Wired `ccstat mcp [--config <path>]` in `src/cli.rs` and `src/main.rs` routing all tracing logs to `stderr` so `stdout` carries pure JSON-RPC frames
- [x] Added end-to-end piped binary stdio test in `tests/mcp_stdio_test.rs` plus T3 Code setup docs, MCP config snippet, and scheduled/webhook kickoff recipes in `integrations/t3-code/`

## Final Verification
- `cargo fmt --check`: passed
- `cargo clippy --all-targets -- -D warnings`: passed (0 warnings)
- `TERM=dumb cargo test --workspace`: 377/377 passed
- `TERM=xterm-256color cargo test --workspace`: 377/377 passed
- `node --test integrations/herdr-tokenmaxx/test/tokenmaxx.test.mjs`: 8/8 passed
- `tsc --noEmit -p integrations/pi-tokenmaxx/tsconfig.json`: passed (0 errors)
- `bun test integrations/pi-tokenmaxx/test/pi-tokenmaxx.test.ts`: 7/7 passed
- `integrations/t3-code/mcp-config.example.json`: valid JSON
