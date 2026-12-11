# Progress

## Status
Slice 4 (`#5`) Complete — Slices 5–8 (`#6`–`#9`) Remaining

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

## Verification
- `cargo fmt --check`: passed
- `cargo clippy --all-targets -- -D warnings`: passed (0 warnings)
- `TERM=dumb cargo test --workspace`: 361/361 passed
- `TERM=xterm-256color cargo test --workspace`: 361/361 passed
- Live smoke tests (`ccstat quota --provider claude --no-cache`, `--provider cliproxy --no-cache`, `ccstat quota --no-cache`, `ccstat quota --statusline`): passed cleanly with 8 live buckets (`antigravity`, `codex`, `zai`) and zero credential leakage
