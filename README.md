# ccstat

[![Crates.io](https://img.shields.io/crates/v/ccstat.svg)](https://crates.io/crates/ccstat)
[![Docker Hub](https://img.shields.io/docker/v/hydai/ccstat?label=docker&sort=semver)](https://hub.docker.com/r/hydai/ccstat)

Analyze AI coding tool usage data from local log files.

## Overview

ccstat is a high-performance Rust CLI tool that processes usage logs from multiple AI coding tools (Claude, Codex, OpenCode, Amp, Pi), calculates costs using LiteLLM pricing data, and provides various reporting views including daily, weekly, monthly, session-based, and 5-hour billing block reports.

This project is inspired by [ccusage](https://github.com/ryoppippi/ccusage) and is a Rust reimplementation (RIIR - Rewrite It In Rust) of the original TypeScript tool, offering:
- 50-70% reduction in memory usage
- 2-3x faster processing speed
- Zero memory leaks through RAII
- Better error handling and recovery

## What's New in v0.6

- **Live Quota & Tokenmaxx Engine (`ccstat quota`)** — Track remaining percentages, reset countdowns, surplus capacity, and pacing recommendations (`PUSH!`, `UPGRADE`, `OK`, `THROTTLE`, `EMPTY`) across Codex, Antigravity (Gemini + 3P), Z.ai Coding Plan, CLIProxyAPI, and Claude
- **Loopback HTTP & MCP Servers (`ccstat serve`, `ccstat mcp`)** — Feed native T3 Code Nightly `usageLimitSources` (`kind: "http"`), expose `ccstat_quota` / `ccstat_alerts` / `ccstat_usage_summary` over stdio JSON-RPC 2.0, and render interactive `ui://ccstat/quota` MCP Apps
- **Cross-Platform Integrations** — Plugins and extensions for Pi Coding Agent, Herdr TUI, Herdr Desktop, and T3 Code across macOS, Linux, and Windows
- **Multi-Provider Support** — Analyze usage from Claude, Codex, OpenCode, Amp, and Pi Agent in a single tool
- **`ccstat all`** — Combine data across all providers in one report
- **Per-Model Cost Breakdown** — See costs broken down by model within each report
- **Cost Estimation** — Token costs calculated from live LiteLLM pricing data with offline fallback
- **Live Billing Block Monitor** — Real-time ASCII dashboard with progress bars, burn rate, and spend projections
- **`ccstat watch`** — One-command shortcut for the live billing block monitor
- **Weekly Reports** — Aggregate usage by week with configurable start-of-week
- **Statusline Integration** — Real-time usage in Claude Code's status bar

## Basic Commands

| Command | Description |
|---------|-------------|
| `ccstat` | Today's usage (default: daily report) |
| `ccstat quota` | Live multi-provider quota headroom, reset timers, and tokenmaxx pacing |
| `ccstat serve` | Loopback HTTP quota server (`/v1/quota-accounts`) for T3 Code Nightly |
| `ccstat mcp` | Stdio MCP JSON-RPC 2.0 + `ui://ccstat/quota` MCP App server |
| `ccstat daily` | Daily token usage and costs |
| `ccstat weekly` | Weekly aggregated totals |
| `ccstat monthly` | Monthly aggregated totals |
| `ccstat session` | Per-session usage breakdown |
| `ccstat blocks` | 5-hour billing block tracking |
| `ccstat watch` | Live billing block monitor |
| `ccstat statusline` | Claude Code status bar integration |

### Multi-Provider

| Command | Description |
|---------|-------------|
| `ccstat codex daily` | Codex usage |
| `ccstat opencode monthly` | OpenCode usage |
| `ccstat amp session` | Amp usage |
| `ccstat pi daily` | Pi Agent usage |
| `ccstat all monthly` | All providers combined |

### Useful Flags

| Flag | Effect |
|------|--------|
| `--json` | JSON output |
| `--watch` | Live auto-refresh |
| `--since 2025-01` | Filter start date |
| `--until 2025-06` | Filter end date |
| `--project NAME` | Filter by project |
| `--verbose` / `-v` | Show info messages |
| `--full-model-names` | Don't shorten model names |

## Features

- 🔌 **Multi-Provider Support**: Claude, Codex, OpenCode, Amp, and Pi Agent
- 📊 **Multiple Report Types**: Daily, weekly, monthly, session, and billing block views
- 💰 **Cost Estimation**: Calculates costs from [LiteLLM](https://github.com/BerriAI/litellm) pricing data (see [Pricing & Cost Estimates](#pricing--cost-estimates))
- 🔍 **Automatic Discovery**: Finds provider data directories across platforms
- 📈 **Flexible Output**: Table format for humans, JSON for machines
- 🚀 **High Performance**: Stream processing with minimal memory footprint
- 👀 **Universal Live Monitoring**: Real-time tracking with auto-refresh for ALL commands
- 📊 **Live Billing Block Monitor**: Visual ASCII art display with progress bars, burn rate, and projections
- 🎨 **Watch Command Alias**: Quick `ccstat watch` shortcut for live billing block monitoring
- 💸 **Custom Cost Limits**: Set your own maximum cost threshold for progress calculations
- ⚡ **Performance Options**: Parallel processing, string interning, arena allocation
- 🔧 **Advanced Filtering**: By date, project, instance, and more
- 🌍 **Timezone Support**: Accurate daily aggregation across different timezones
- 📊 **Statusline Integration**: Real-time usage monitoring for Claude Code status bar
- 🎯 **Model Name Simplification**: Shortened model names with `--full-model-names` option

## Installation

### From crates.io

The easiest way to install ccstat is using cargo:

```bash
cargo install ccstat
```

### From Source

```bash
# Clone the repository
git clone https://github.com/hydai/ccstat
cd ccstat

# Build and install
cargo install --path .
```

### Pre-built Binaries

Download the latest release for your platform from the [releases page](https://github.com/hydai/ccstat/releases).

### Docker

You can run ccstat using Docker without installing Rust or building from source:

```bash
# Pull the latest image
docker pull hydai/ccstat:latest

# Run ccstat with your Claude data directory mounted
docker run -v "$HOME/.claude:/data:ro" hydai/ccstat daily

# Use a specific version
docker run -v "$HOME/.claude:/data:ro" hydai/ccstat:v1.0.0 monthly

# Run with custom options
docker run -v "$HOME/.claude:/data:ro" hydai/ccstat daily --json --since 2024-01-01
```

For Linux users, the path is the same:
```bash
docker run -v "$HOME/.claude:/data:ro" hydai/ccstat daily
```

For Windows users (PowerShell):
```powershell
docker run -v "$env:APPDATA\Claude:/data:ro" hydai/ccstat daily
```

The Docker image is multi-platform and supports both `linux/amd64` and `linux/arm64` architectures.

## Quick Start

```bash
# View today's usage (defaults to daily command)
ccstat

# View with informational messages
ccstat --verbose

# View this month's usage
ccstat monthly

# View this week's usage
ccstat weekly

# View all sessions with costs
ccstat session

# Multi-provider support (default provider is claude)
ccstat codex daily               # Codex daily usage
ccstat opencode monthly          # OpenCode monthly usage
ccstat amp session               # Amp session analysis
ccstat pi daily                  # Pi Agent daily usage
ccstat all monthly               # All providers combined

# Show statusline for Claude Code integration
ccstat statusline

# Export data as JSON for further processing (global option)
ccstat --json > usage.json

# Live monitoring (works with all commands)
ccstat --watch                    # Watch daily usage (default)
ccstat monthly --watch            # Watch monthly aggregations
ccstat session --watch            # Watch active sessions
ccstat blocks --watch --active    # Visual live billing block monitor with progress bars

# Quick alias for live billing block monitor
ccstat watch                      # Same as blocks --watch --active
ccstat watch --max-cost 150       # Set custom $150 limit for progress bars
```

## Usage

### Daily Usage Report

Show daily token usage and costs. The daily command is the default when no command is specified.

```bash
# Default table output (these are equivalent)
ccstat
ccstat daily

# Common options can be used globally or with commands
ccstat --json                               # JSON output (global)
ccstat daily --json                         # JSON output (command-specific, backward compatible)

# Filter by date range (accepts YYYY-MM-DD or YYYY-MM format)
ccstat --since 2024-01-01 --until 2024-01-31
ccstat --since 2024-01                      # From January 2024

# Daily-specific options
ccstat daily --instances                    # Show per-instance breakdown
ccstat daily --detailed                     # Show detailed token info

# Live monitoring (global option, works with all commands)
ccstat --watch                              # Watch daily usage (default)
ccstat --watch --interval 30                # Custom refresh interval

# Global options work with all commands
ccstat --project my-project                 # Filter by project
ccstat --timezone "America/New_York"        # Use specific timezone
ccstat --utc                                # Force UTC timezone
ccstat --full-model-names                   # Show full model names

# Performance options (global)
ccstat --intern                             # Use string interning
ccstat --arena                              # Use arena allocation
```

### Monthly Summary

Aggregate usage by month:

```bash
# Monthly totals
ccstat monthly

# Filter specific months (accepts YYYY-MM-DD or YYYY-MM format)
ccstat monthly --since 2024-01-01 --until 2024-03-31
ccstat monthly --since 2024-01 --until 2024-03  # Also works

# Live monitoring
ccstat monthly --watch                      # Watch monthly aggregations
ccstat monthly --watch --interval 10        # Custom refresh interval

# JSON output
ccstat monthly --json

# Filter by project
ccstat monthly --project my-project

# Timezone configuration
ccstat monthly --timezone "Asia/Tokyo"      # Use specific timezone
ccstat monthly --utc                        # Force UTC timezone

# Model display options
ccstat monthly --full-model-names           # Show full model names
```

### Weekly Summary

Aggregate usage by week:

```bash
# Weekly totals (weeks start on Sunday by default)
ccstat weekly

# Custom start day
ccstat weekly --start-of-week monday

# With date filtering and JSON output
ccstat weekly --since 2025-01-01 --json

# Live monitoring
ccstat weekly --watch
```

### Session Analysis

Analyze individual sessions:

```bash
# List all sessions
ccstat session

# Live monitoring
ccstat session --watch                      # Watch active sessions
ccstat session --watch --interval 5         # Refresh every 5 seconds

# JSON output with full details
ccstat session --json

# Filter by date range
ccstat session --since 2024-01-01 --until 2024-01-31

# Filter by project
ccstat session --project my-project

# Timezone configuration
ccstat session --timezone "Europe/London"   # Use specific timezone
ccstat session --utc                        # Force UTC timezone

# Model display options
ccstat session --full-model-names           # Show full model names

# Different cost calculation modes
ccstat session --mode calculate   # Always calculate from tokens
ccstat session --mode display     # Use pre-calculated costs only
```

### Billing Blocks

Track 5-hour billing blocks:

```bash
# Show all blocks
ccstat blocks

# Live monitoring
ccstat blocks --watch                       # Watch billing blocks update
ccstat blocks --watch --active              # Visual live monitor with progress bars (recommended)
ccstat blocks --watch --interval 10         # Custom refresh interval
ccstat blocks --watch --active --max-cost 100 # Set custom $100 limit for progress calculations

# Only active blocks
ccstat blocks --active

# Recent blocks (last 24h)
ccstat blocks --recent

# JSON output
ccstat blocks --json

# Filter by project
ccstat blocks --project my-project

# Filter by date range
ccstat blocks --since 2025-08-01
ccstat blocks --since 2025-08-01 --until 2025-08-15

# Set token limit for warnings
ccstat blocks --token-limit "80%"

# Custom billing block duration (default: 5 hours)
ccstat blocks --session-duration 3.0

# Timezone configuration
ccstat blocks --timezone "America/New_York"  # Use specific timezone
ccstat blocks --utc                          # Force UTC timezone

# Model display options
ccstat blocks --full-model-names            # Show full model names
```

#### Live Billing Block Monitor

The `--watch --active` combination provides a rich visual monitoring interface for active billing blocks:

```bash
ccstat blocks --watch --active
```

This displays a real-time ASCII art dashboard with:

- **TIME Progress Bar**: Shows how much of the current 5-hour billing block has elapsed
  - Visual progress bar with percentage completion
  - Start time, elapsed time, and time remaining until block ends

- **USAGE Progress Bar**: Tracks current cost and token consumption
  - Real-time cost tracking against monthly limit
  - Burn rate indicator (NORMAL/ELEVATED) based on usage patterns
  - Total tokens consumed in the current block

- **PROJECTION Progress Bar**: Estimates final cost for the billing block
  - Status indicator (WITHIN LIMITS/APPROACHING LIMIT/OVER LIMIT)
  - Projected final cost based on current burn rate

- **Summary Line**: Shows active models, number of sessions, and projects

The monitor refreshes every 5 seconds by default (customizable with `--interval`) and provides an at-a-glance view of your Claude Code usage patterns and spending.

### Watch Command (Quick Access)

The `watch` command provides a convenient alias for the most common live monitoring use case:

```bash
# Quick access to live billing block monitor
ccstat watch                         # Equivalent to: ccstat blocks --watch --active

# Set custom cost limit
ccstat watch --max-cost 100          # Use $100 as the maximum for progress bars
ccstat watch --max-cost 250          # Use $250 for users with higher limits

# Combine with global options
ccstat watch --interval 10           # Refresh every 10 seconds
ccstat watch --project my-project    # Filter by specific project
```

The `--max-cost` option allows you to customize the cost limit used for:
- Progress bar calculations in the USAGE section
- Projection warnings in the PROJECTION section
- Status indicators (WITHIN LIMITS/APPROACHING LIMIT/OVER LIMIT)

If not specified, the tool automatically uses the highest historical cost from your billing blocks.

### Pricing & Cost Estimates

Cost figures are **estimates**, not invoices. Here's how they're calculated:

**Data source:** Pricing is fetched at runtime from the [LiteLLM pricing data](https://github.com/BerriAI/litellm/blob/main/model_prices_and_context_window.json) on GitHub. An embedded snapshot in `crates/ccstat-pricing/embedded/pricing.json` serves as an offline fallback when the network is unavailable. The embedded data is updated manually — it is not auto-refreshed.

**Cache token pricing:** Many models (Claude, GPT-5.x, etc.) support prompt caching, where cached input tokens are billed at a discounted rate (typically 10% of the standard input price). ccstat uses the `cache_read_input_token_cost` field from LiteLLM data when available. If a model's cache pricing is not in LiteLLM, cache read tokens are priced at the standard input rate.

**When costs may be inaccurate:**
- New or recently released models may not have pricing data in LiteLLM yet
- Enterprise/volume discounts, credits, or free tiers are not reflected
- Some providers (Codex) don't report cache creation tokens, only cache reads
- Models used through non-standard providers may match incorrect pricing via fuzzy lookup
- The embedded pricing snapshot may be stale — costs may differ from the live LiteLLM data

**Cost calculation modes:**

```bash
# Auto (default) - uses pre-calculated cost from provider data when available,
# otherwise calculates from token counts × LiteLLM pricing
ccstat daily --mode auto

# Always calculate from tokens × pricing (ignores provider-provided costs)
ccstat daily --mode calculate

# Only use pre-calculated costs from provider data (errors if unavailable)
ccstat daily --mode display
```

### Detailed Output Mode

Get detailed token information for each API call:

```bash
# Show individual entries for daily usage
ccstat daily --detailed

# Detailed mode with JSON output
ccstat daily --detailed --json

# Detailed mode for specific date
ccstat daily --detailed --since 2024-01-15 --until 2024-01-15
```

### Statusline Command

Real-time usage monitoring for Claude Code integration:

```bash
# Basic statusline output (requires JSON input from stdin)
echo '{"session_id": "test", "model": {"id": "claude-3-opus", "display_name": "Claude 3 Opus"}}' | ccstat statusline

# Customize monthly fee (default: $200)
ccstat statusline --monthly-fee 250

# Disable colored output
ccstat statusline --no-color

# Show date and time
ccstat statusline --show-date

# Show git branch
ccstat statusline --show-git
```

**Important**: The statusline command is designed to be called by Claude Code and expects JSON input from stdin. It will:
- Return an error immediately if run interactively in a terminal (TTY detection)
- Timeout after 5 seconds if stdin doesn't provide input
- Example usage: `echo '{"session_id": "test", "model": {"id": "claude-3-opus", "display_name": "Claude 3 Opus"}}' | ccstat statusline`

The statusline command is optimized for minimal memory footprint and fast response times, making it ideal for integration with Claude Code's status bar.

### Performance Options

Optimize for large datasets:

```bash
# Parallel processing is always enabled
ccstat daily

# Use string interning to reduce memory
ccstat daily --intern

# Use arena allocation for better performance
ccstat daily --arena

# Combine all optimizations
ccstat daily --intern --arena
```

## Output Examples

### Live Billing Block Monitor

When using `ccstat blocks --watch --active`, you get a visual dashboard:

```
+--------------------------------------------------------------------------------------------------+
|                               CCSTAT - LIVE BILLING BLOCK MONITOR                                |
+--------------------------------------------------------------------------------------------------+

| TIME         [##################......................]   46.0%                                  |
|    Started: 19:00:00  Elapsed: 2h 18m  Remaining: 2h 41m (00:00:00)                              |

| USAGE        [#############...........................]   32.9% ($   68.49/$  208.37)            |
|    Cost: $   68.49  (Burn: $0.496/min ELEVATED)  Tokens: 31,321,720                              |

| PROJECTION   [############################............]   71.2% ($  148.39/$  208.37)            |
|    Status: WITHIN LIMITS  Projected Cost: $  148.39                                              |

| Models: Opus 4.1, Sonnet 4  Sessions: 10  Projects: 2                                            |
+--------------------------------------------------------------------------------------------------+
|                            Refreshing every 5s - Press Ctrl+C to stop                            |
+--------------------------------------------------------------------------------------------------+
```

This provides:
- Real-time progress tracking for the current 5-hour billing block
- Visual indicators for usage against monthly limits
- Burn rate monitoring to detect unusual usage patterns
- Projected costs to help stay within budget

### Table Format (Default)

```
┌────────────┬───────────┬──────────┬──────────────┬────────────┬───────────┬──────────┬─────────────────┐
│    Date    │   Input   │  Output  │ Cache Create │ Cache Read │   Total   │   Cost   │     Models      │
├────────────┼───────────┼──────────┼──────────────┼────────────┼───────────┼──────────┼─────────────────┤
│ 2024-01-15 │ 1,234,567 │  123,456 │      12,345  │     1,234  │ 1,371,602 │  $12.35  │ claude-3-opus   │
│ 2024-01-16 │ 2,345,678 │  234,567 │      23,456  │     2,345  │ 2,606,046 │  $23.46  │ claude-3-sonnet │
├────────────┼───────────┼──────────┼──────────────┼────────────┼───────────┼──────────┼─────────────────┤
│   TOTAL    │ 3,580,245 │  358,023 │      35,801  │     3,579  │ 3,977,648 │  $35.81  │                 │
└────────────┴───────────┴──────────┴──────────────┴────────────┴───────────┴──────────┴─────────────────┘
```

### JSON Format

```json
{
  "daily": [
    {
      "date": "2024-01-15",
      "tokens": {
        "input_tokens": 1234567,
        "output_tokens": 123456,
        "cache_creation_tokens": 12345,
        "cache_read_tokens": 1234,
        "total": 1371602
      },
      "total_cost": 12.35,
      "models_used": ["claude-3-opus"]
    }
  ],
  "totals": {
    "tokens": {
      "input_tokens": 3580245,
      "output_tokens": 358023,
      "cache_creation_tokens": 35801,
      "cache_read_tokens": 3579,
      "total": 3977648
    },
    "total_cost": 35.81
  }
}
```

### Quota Tracking & Tokenmaxx Pacing (`ccstat quota`, `ccstat serve`, `ccstat mcp`)

Inspect remaining subscription quotas, reset countdowns, and pacing urgency so you can push flagship/fast models before unused reset capacity expires or throttle before hitting limits:

```bash
# Full table of remaining windows, reset countdowns, and recommendations
ccstat quota

# Single-line bar readout (<= 78 chars for status bars / Herdr / Pi)
ccstat quota --statusline

# Machine-readable JSON & deduplicated actionable alerts
ccstat quota --json
ccstat quota --alerts-only --json

# Live watcher loop (evaluations + optional webhook dispatch)
ccstat quota --watch --interval 300

# Loopback HTTP source for T3 Code Nightly (`usageLimitSources` kind = "http")
ccstat serve --bind 127.0.0.1:8787

# Stdio MCP JSON-RPC 2.0 server (`ccstat_quota`, `ccstat_alerts`, `ccstat_usage_summary` + `ui://ccstat/quota`)
ccstat mcp
```

Optional quota configuration lives in `config.toml` (see [Platform Paths](#platform-setup--usage-macos-linux-windows) below) or `--config <path>`:

```toml
[quota]
cache_ttl_secs = 60

[quota.codex]
enabled = true

[quota.antigravity]
enabled = true

[quota.zai]
enabled = true
api_key_env = "ZAI_API_KEY"

[quota.cliproxy]
enabled = true
# import_t3_settings = true   # opt-in read-only import of CLIProxyAPI hubs from T3 settings

[quota.claude]
enabled = true
use_oauth_api = false
fallback_local_blocks = true

[quota.alerts]
cooldown_secs = 1800
# webhook_url = "http://127.0.0.1:3773/api/hooks/<taskId>/<token>"
# webhook_secret_env = "T3_TOKENMAXX_WEBHOOK_SECRET"
```

### Integrations & Plugins

| Integration | Surface | README |
|---|---|---|
| **Pi Coding Agent (`pi-tokenmaxx`)** | `/quota`, `get_quota_status` tool, status bar | [`integrations/pi-tokenmaxx`](./integrations/pi-tokenmaxx/README.md) |
| **Herdr TUI (`ccstat.tokenmaxx`)** | `tab_bar_right`, `$quota` sidebar token, popup, toasts | [`integrations/herdr-tokenmaxx`](./integrations/herdr-tokenmaxx/README.md) |
| **Herdr Desktop (`tokenmaxx`)** | Native GPUI sidebar widget, overlay modal, toasts, Dock badge | [`integrations/herdr-desktop-tokenmaxx`](./integrations/herdr-desktop-tokenmaxx/README.md) |
| **T3 Code** | `ccstat serve` HTTP usage UI, MCP App `ui://ccstat/quota`, webhooks | [`integrations/t3-code`](./integrations/t3-code/README.md) |

## Platform Setup & Usage (macOS, Linux, Windows)

### 1. Build & Install Binary

**macOS (zsh / bash):**
```bash
git clone https://github.com/tayiorbeii/token-stats.git
cd token-stats
cargo install --path .
# Ensure ~/.cargo/bin is on PATH (optional convenience symlink into ~/.local/bin):
mkdir -p ~/.local/bin && ln -sf "$HOME/.cargo/bin/ccstat" "$HOME/.local/bin/ccstat"
ccstat --version
```

**Linux (bash / zsh):**
```bash
git clone https://github.com/tayiorbeii/token-stats.git
cd token-stats
cargo install --path .
# Ensure $HOME/.cargo/bin is exported in ~/.bashrc or ~/.zshrc:
export PATH="$HOME/.cargo/bin:$PATH"
ccstat --version
```

**Windows (PowerShell):**
```powershell
git clone https://github.com/tayiorbeii/token-stats.git
Set-Location token-stats
cargo install --path .
# Cargo installs to $env:USERPROFILE\.cargo\bin\ccstat.exe (added to User PATH by rustup)
ccstat --version

# Pipe statusline JSON in PowerShell using single quotes:
'{"session_id":"test","model":{"id":"claude-3-opus","display_name":"Claude 3 Opus"}}' | ccstat statusline
```

### 2. Platform Paths (Config, Cache, & Logs)

`ccstat` follows OS-standard directories (via Rust `dirs`):

| Item | macOS | Linux | Windows |
|---|---|---|---|
| **Quota config** | `~/Library/Application Support/ccstat/config.toml` | `~/.config/ccstat/config.toml` (`$XDG_CONFIG_HOME/ccstat/`) | `%APPDATA%\ccstat\config.toml` |
| **Quota cache & alert state** | `~/Library/Caches/ccstat/` | `~/.cache/ccstat/` (`$XDG_CACHE_HOME/ccstat/`) | `%LOCALAPPDATA%\ccstat\` |
| **Claude Code logs** | `~/.claude/` | `~/.claude/` | `%APPDATA%\Claude\` (or `%USERPROFILE%\.claude\`) |
| **Codex sessions** | `~/.codex/sessions/` | `~/.codex/sessions/` | `%USERPROFILE%\.codex\sessions\` |
| **OpenCode storage** | `~/.local/share/opencode/storage/` | `~/.local/share/opencode/storage/` | `%LOCALAPPDATA%\opencode\storage\` |
| **Amp threads** | `~/.local/share/amp/threads/` | `~/.local/share/amp/threads/` | `%LOCALAPPDATA%\amp\threads\` |
| **Pi Agent sessions** | `~/.pi/agent/sessions/` | `~/.pi/agent/sessions/` | `%USERPROFILE%\.pi\agent\sessions\` |

Use `--config <PATH>` on any `ccstat quota`, `ccstat serve`, or `ccstat mcp` invocation to override the default config path.

### 3. Provider Credentials & Background Daemons per OS

**macOS (`~/.zshrc` + optional `launchd`):**
```bash
export ZAI_API_KEY="..."                 # Optional: Z.ai Coding Plan quota
export CCSTAT_SERVE_TOKEN="..."          # Optional: Bearer token for `ccstat serve`
# `agy` (Antigravity) and `~/.codex/sessions/` are auto-discovered when installed.
```
For background T3 Code HTTP serving on macOS, see [`integrations/t3-code/ccstat-serve.launchd.plist.example`](./integrations/t3-code/ccstat-serve.launchd.plist.example).

**Linux (`~/.bashrc` / `~/.zshrc` + optional `systemd --user`):**
```bash
export ZAI_API_KEY="..."
export CCSTAT_SERVE_TOKEN="..."
```
```ini
# ~/.config/systemd/user/ccstat-serve.service
[Unit]
Description=ccstat HTTP quota server

[Service]
ExecStart=%h/.cargo/bin/ccstat serve --bind 127.0.0.1:8787 --alert-interval 300
Restart=on-failure

[Install]
WantedBy=default.target
```

**Windows (PowerShell + Task Scheduler / background process):**
```powershell
# Persist environment variables for new shells & GUI apps:
setx ZAI_API_KEY "your-key-here"
setx CCSTAT_SERVE_TOKEN "your-loopback-token"

# Run the HTTP quota server in the current PowerShell session:
ccstat serve --bind 127.0.0.1:8787

# Or launch detached in the background:
Start-Process -WindowStyle Hidden ccstat -ArgumentList "serve","--bind","127.0.0.1:8787","--alert-interval","300"
```

## Configuration

### Environment Variables

Provider & quota overrides:
- `CLAUDE_DATA_PATH`: Override default Claude data directory location
- `CODEX_HOME`: Override Codex home directory (default: `~/.codex`)
- `OPENCODE_DATA_DIR`: Override OpenCode data directory (default: `~/.local/share/opencode`)
- `AMP_DATA_DIR`: Override Amp data directory (default: `~/.local/share/amp`)
- `PI_AGENT_DIR`: Override Pi Agent directory (default: `~/.pi/agent`)
- `ZAI_API_KEY`: Z.ai Coding Plan API key (used by `ccstat quota`)
- `CCSTAT_SERVE_TOKEN`: Optional Bearer token protecting `/v1/*` routes in `ccstat serve`
- `CCSTAT_BIN`: Override `ccstat` executable path used by Pi, Herdr, and T3 helper scripts

Other:
- `RUST_LOG`: Control logging level (e.g., `RUST_LOG=ccstat=debug`)

### Logging Behavior

ccstat runs in quiet mode by default (only warnings and errors are shown; `ccstat mcp` and `ccstat serve` write all logs to `stderr`):
- Use `--verbose` or `-v` flag to show informational messages
- `RUST_LOG` environment variable can override these defaults

## Using as a Library

ccstat can also be used as a Rust library. Add to your `Cargo.toml`:

```toml
[dependencies]
ccstat = "0.6.1"
```

Example usage:

```rust
use ccstat::{
    data_loader::DataLoader,
    aggregation::Aggregator,
    cost_calculator::CostCalculator,
    pricing_fetcher::PricingFetcher,
    timezone::TimezoneConfig,
    types::CostMode,
};
use std::sync::Arc;

#[tokio::main]
async fn main() -> ccstat::Result<()> {
    // Initialize components
    let data_loader = DataLoader::new().await?;
    let pricing_fetcher = Arc::new(PricingFetcher::new(false).await);
    let cost_calculator = Arc::new(CostCalculator::new(pricing_fetcher));
    let aggregator = Aggregator::new(cost_calculator, TimezoneConfig::default());

    // Load and aggregate usage data
    let entries = data_loader.load_usage_entries_parallel();
    let daily_data = aggregator.aggregate_daily(entries, CostMode::Auto).await?;

    for day in &daily_data {
        println!("{}: {} tokens", day.date, day.tokens.total());
    }

    Ok(())
}
```

See the `examples/` directory for more usage examples.

## Development

### Building from Source

```bash
# Debug build
cargo build

# Release build with optimizations
cargo build --release

# Run tests
cargo test

# Run benchmarks
cargo bench
```

### Architecture

The project is a Cargo workspace with the main binary crate, library crates, and editor/terminal integrations:

- **`src/`** - Main binary crate (CLI entry point, aggregation, live monitor, quota/serve/mcp commands, statusline)
- **`crates/ccstat-core`** - Core types, error handling, filters, timezone, model formatting, memory optimization
- **`crates/ccstat-pricing`** - LiteLLM API client with caching and token-based cost calculations
- **`crates/ccstat-terminal`** - Table/JSON/quota formatters and billing block monitor UI
- **`crates/ccstat-quota`** - Live multi-provider quota collector, pacing engine, alert store, and `QuotaHttpServer` (`ccstat serve`)
- **`crates/ccstat-mcp`** - Stdio MCP JSON-RPC 2.0 server and `ui://ccstat/quota` MCP App HTML renderer
- **`crates/ccstat-provider-claude`** - Claude Code data loader
- **`crates/ccstat-provider-codex`** - Codex data loader
- **`crates/ccstat-provider-opencode`** - OpenCode data loader
- **`crates/ccstat-provider-amp`** - Amp data loader
- **`crates/ccstat-provider-pi`** - Pi Agent data loader
- **`integrations/`** - Native plugins & helpers for `pi-tokenmaxx`, `herdr-tokenmaxx`, `herdr-desktop-tokenmaxx`, and `t3-code`

### Contributing

1. Fork the repository
2. Create a feature branch
3. Make your changes with tests
4. Run `cargo fmt` and `cargo clippy`
5. Submit a pull request

## Troubleshooting

### Common Issues

**No data found:**
- Ensure the AI coding tool has been used and has generated usage logs
- Check if data exists in the expected location (see Data Locations above)
- Try setting the appropriate environment variable (e.g., `CLAUDE_DATA_PATH`, `CODEX_HOME`)

**Permission errors:**
- ccstat needs read access to Claude data directory
- On Unix systems, check directory permissions

**Pricing data unavailable:**
- ccstat will use embedded pricing data if LiteLLM API is unavailable
- Check internet connection for latest pricing

**Memory issues with large datasets:**
- Parallel processing is always enabled for better performance
- Use `--intern` flag to reduce memory usage for repeated strings
- Use `--arena` flag for more efficient memory allocation

### Debug Mode

Enable debug logging to troubleshoot issues:

```bash
RUST_LOG=ccstat=debug ccstat daily
```

## License

MIT License - see [LICENSE](LICENSE) file for details.

## Acknowledgments

- [ccusage](https://github.com/ryoppippi/ccusage) - The original TypeScript implementation that inspired this project
- [LiteLLM](https://github.com/BerriAI/litellm) for model pricing data
- Claude by Anthropic for the usage data format
