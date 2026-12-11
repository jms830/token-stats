# Progress

## Status
WIP Stabilized & Quota/Tokenmaxx Plan Ready

## Completed Work

### WIP Stabilization (Fixed & Verified)
- [x] Consolidated `ModelTier` into `crates/ccstat-core/src/tier.rs` (added `PartialOrd`/`Ord`, fixed `has_mini_token()` boundary checks, added `gpt-5*-codex`, `o4`, `gpt-4.5`, `gemini-2.5-pro`, `gemini-3`/`4`, `orchestrator` (`neon`/`carbon`/`argon`), `claude-4` non-sonnet/haiku, `glm-5`/`glm-4.7`, `deepseek`, `hydrogen`, and shared `render_tier_blocks()`)
- [x] Removed duplicate local `ModelTier` fallback in `crates/ccstat-terminal/src/output.rs` and wired it directly to `ccstat_core::tier`
- [x] Fixed Unicode and ANSI cell width, truncation, and banner alignment bugs in `crates/ccstat-terminal/src/output.rs` using `console::measure_text_width` / `console::truncate_str`
- [x] Fixed `collapse_priority` drop order (dropping `Top Models` before `Tier Mix`), widest-first `shrink_columns_to_fit`, `CCSTAT_WIDTH` / non-TTY width guard, `TERM=dumb` + `NO_COLOR` fancy-output suppression, and deterministic `with_max_width` test coverage
- [x] Fixed `claude-4.5-sonnet`, `claude-sonnet-4-5*`, and `claude-sonnet-4.5` rates in `crates/ccstat-pricing/embedded/pricing.json` (`test_sonnet_45_model_pricing` now passes)
- [x] Applied `month_filter` inside `CommandType::Yearly` watch handling in `src/live_monitor.rs`
- [x] Added `~/.t3/claude-cliproxyapi` (when `projects/` exists) auto-discovery with path canonicalization deduplication in `crates/ccstat-provider-claude/src/data_loader.rs`
- [x] Isolated `live_monitor::tests::create_mock_data_loader` to an in-memory/tempdir fixture via `DataLoader::from_paths`
- [x] Added `releases/` and `.omx/` to `.gitignore`

### PRD, Vertical Slices, GitHub Issues & Automation
- [x] Authored vertical-slice implementation plan in `plans/quota-tokenmaxx-plan.md`
- [x] Enabled Issues on `tayiorbeii/token-stats` and created Parent PRD issue `#1`
- [x] Created and natively linked 8 vertical-slice sub-issues `#2`–`#9` covering Codex, Antigravity (Gemini + 3P), Z.ai Coding Plan, CLIProxyAPI + Claude fallback, Tokenmaxx alerts/cooldown/watch, Herdr / Herdr Desktop plugin, Pi extension, and T3 Code MCP + scheduled/webhook kickoff
- [x] Scheduled 15-minute T3 Code completion check (`scheduled-task:6b108544-dc82-4344-aebf-d18395d121c6`)

## Verification
- `cargo fmt --check`: passed
- `cargo clippy --all-targets -- -D warnings`: passed (0 warnings)
- `TERM=dumb cargo test --workspace`: passed (0 failures across all unit, integration, and doc tests)
- `TERM=xterm-256color cargo test --workspace`: passed (0 failures across all unit, integration, and doc tests)
