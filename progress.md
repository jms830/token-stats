# Progress

## Status
Slice 1 (`#2`) Complete — Slices 2–8 (`#3`–`#9`) Remaining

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

## Verification
- `cargo fmt --check`: passed
- `cargo clippy --all-targets -- -D warnings`: passed (0 warnings)
- `TERM=dumb cargo test --workspace`: 334/334 passed (310 unit/integration + 24 doc-tests)
- `TERM=xterm-256color cargo test --workspace`: 334/334 passed (310 unit/integration + 24 doc-tests)
- Live smoke tests (`ccstat quota`, `--statusline`, `--provider codex --no-cache --json`, `--alerts-only`): passed against local Codex session telemetry
