# token-stats (`ccstat` + Tokenmaxx)

A fork of [hydai/ccstat](https://github.com/hydai/ccstat) that adds **live subscription quota tracking** and **tokenmaxx alerts**. Use it to spend the quota you already pay for before it resets: it tells you when to start work on a higher-tier model or fast mode, and when to ease off.

It still has all of upstream `ccstat`: usage and cost reports for Claude, Codex, OpenCode, Amp, and Pi (plus oh-my-pi). On top of that it adds a quota engine, an HTTP server and an MCP server, and plugins for **Pi**, **Herdr TUI**, **Herdr Desktop**, and **T3 Code**.

> The binary is still called `ccstat`. Installing this fork replaces an upstream `ccstat` from crates.io on your `PATH`. Everything upstream does still works; see the [upstream README](https://github.com/hydai/ccstat#readme) for the full report reference.

---

## What this fork adds

### 1. Live quota and pacing (`ccstat quota`)

For each provider and window, `ccstat quota` reads how much quota is left and when it resets. It compares that with how much of the window has gone by and gives each window a **pacing state**:

| State | Meaning | Suggested action |
|---|---|---|
| `PUSH!` | Lots of quota left and the reset is close | Start work now on a flagship model or fast mode |
| `UPGRADE` | More quota left than the time remaining needs | Use a higher model tier |
| `OK` | On pace | Keep going as you are |
| `THROTTLE` | Using quota faster than the window allows | Step down a tier or switch provider |
| `EMPTY` | Quota used up | Switch provider |

**Supported quota sources:**

| Provider | Source | Notes |
|---|---|---|
| **Codex** | `~/.codex/sessions/` rate-limit events | Works offline; includes plan type and credits |
| **Antigravity** (Gemini + Claude/GPT pools) | `agy usage --json` | Requires the `agy` CLI |
| **Z.ai Coding Plan** | Z.ai monitor API | Requires `ZAI_API_KEY`; secrets are redacted in all output |
| **CLIProxyAPI** | Management API (v0 and v8) | One or more hubs; can optionally read hubs from T3 Code settings (read-only) |
| **Claude** | Your Claude Code login's real usage (OAuth usage API: session, week, model-scoped weeks) | Token found automatically: `CLAUDE_CODE_OAUTH_TOKEN`, `~/.claude/.credentials.json`, or the macOS Keychain item `Claude Code-credentials`. ccstat never refreshes the token. If it has expired, the last good reading is shown until its window resets; run `claude` once to refresh. Without a login, it falls back to an offline estimate (`claude/est`) of the 5-hour block, which never raises alerts. |
| **oh-my-pi** (opt-in) | `omp usage --json --redact` | Off by default: ccstat never runs `omp` until you set `[quota.omp] enabled = true`. Once enabled, it is silently skipped when the `omp` CLI is not installed. One set of rows per oh-my-pi login (see [oh-my-pi account labels](#oh-my-pi-account-labels)), which can repeat accounts Codex/Claude already show |

A failing provider does not hide the others: its error is reported on its own row. Snapshots are cached (60 s by default) so status bars stay fast.

### 2. Alerts with cooldown and webhooks

- `ccstat quota --alerts-only` shows only windows that need action.
- Each window has a cooldown (30 minutes by default) so the same alert doesn't repeat. The cooldown is skipped when a window gets more urgent or rolls over to a new reset.
- Alerts can be posted to a webhook, with optional HMAC signing. This works with T3 Code scheduled-task webhooks.

### 3. Servers for other tools

- **`ccstat serve`** is a loopback HTTP server. Its `/v1/quota-accounts` endpoint returns the format T3 Code Nightly expects for a `usageLimitSources` entry with `kind: "http"`, so all your providers appear in T3's own Usage dialog. Optional Bearer auth.
- **`ccstat mcp`** is a stdio MCP server (JSON-RPC 2.0) with the tools `ccstat_quota`, `ccstat_alerts` and `ccstat_usage_summary`. It also serves an MCP App (`ui://ccstat/quota`) that T3 Code shows inside the thread: quota bars, reset timers, a kickoff prompt you can copy, and a `t3code://new` link that opens a new draft.

### 4. Plugins

| Plugin | What you get | Folder |
|---|---|---|
| **Pi Coding Agent** | `/quota` command, a `get_quota_status` tool for agents, and a status-bar readout | [`integrations/pi-tokenmaxx`](./integrations/pi-tokenmaxx/README.md) |
| **Herdr TUI** (0.9.1+) | Tab-bar meter, `$quota` sidebar token, popup dashboard, and grouped alert toasts | [`integrations/herdr-tokenmaxx`](./integrations/herdr-tokenmaxx/README.md) |
| **Herdr Desktop** (0.1.21+) | Sidebar meter card, dashboard dialog, clickable toasts, optional Dock badge | [`integrations/herdr-desktop-tokenmaxx`](./integrations/herdr-desktop-tokenmaxx/README.md) |
| **T3 Code** | Native Usage dialog through `ccstat serve`, the MCP App, and a webhook/deep-link alert helper | [`integrations/t3-code`](./integrations/t3-code/README.md) |

### 5. Fixes and additions to upstream reports

- `ccstat all <report>` combines every provider in one report, with a cost breakdown per model.
- Codex: the model is read from `turn_context`, `reasoning_tokens` are tracked, and input tokens are reclassified so cache tokens are no longer counted twice.
- Pricing: non-Claude models no longer show `$0.00`, and cache tokens are no longer subtracted from input tokens by mistake.
- More stable terminal tables and better model-tier classification.

---

## Installation

### Requirements

- **Rust** (stable, via [rustup](https://rustup.rs)). Needed on every platform.
- **Node.js 18+**, only for the Herdr and T3 Code helper scripts.
- **Optional**, depending on which providers you use: the `agy` CLI (Antigravity), `ZAI_API_KEY` (Z.ai), and a CLIProxyAPI management key.

### Install the `ccstat` binary

**macOS / Linux**

```bash
# Straight from GitHub:
cargo install --git https://github.com/tayiorbeii/token-stats --locked ccstat

# Or from a clone (needed if you want the plugins):
git clone https://github.com/tayiorbeii/token-stats.git
cd token-stats
cargo install --path . --locked

ccstat --version
ccstat quota
```

**Optional: Hermes Agent usage.** `ccstat hermes daily` (and `ccstat all`) read [Hermes Agent](https://github.com/NousResearch/hermes-agent) usage from its SQLite databases (`state.db` plus `profiles/*/state.db` in Hermes' home: `$HERMES_HOME`, else `~/.hermes` on macOS and Linux and `%LOCALAPPDATA%\hermes` on Windows). The databases are opened read-only; SQLite may still create the `-wal`/`-shm` sidecar files next to a database that Hermes keeps in WAL mode, as any reader does. This is off by default because it bundles SQLite, which needs a C compiler to build. Enable it with `--features hermes`, for example `cargo install --path . --locked --features hermes`. Without Hermes installed, or without the feature, nothing changes for the other providers.

Hermes stores cumulative token counters per session, model, billing route and task, not per call. ccstat therefore places each of those rows on the day it was first seen; usage a session's own totals hold beyond its main-loop rows (recorded before Hermes kept per-model rows) goes on the day the session started. Auxiliary calls (title generation, compression, vision, background review) are kept off Hermes' session totals, so their rows add on top. A row that runs across several days counts entirely on its first day. So `--since`/`--until` and daily reports (and weekly ones, through `ccstat all weekly`; there is no `ccstat hermes weekly`) group usage by when a row was first seen, not by when each call happened. Totals over a period that covers whole sessions are exact for the task names ccstat knows run in the main loop (none, `voice_chat`, and the mixture-of-agents tasks); a future main-loop task would be counted twice. In the default `--mode auto`, a recorded cost always counts, even on a call Hermes marks `included` (paid mixture-of-agents advisors), and a row Hermes marks `included` (a subscription) with no recorded cost counts as zero. Session usage beyond the per-model rows keeps any cost Hermes recorded for it; otherwise ccstat prices it by model, since Hermes records no billing status for that usage on its own. `--mode calculate` prices every row from its tokens.

`cargo` installs into `~/.cargo/bin`. Make sure that directory is on your `PATH`, or add a link: `ln -sf ~/.cargo/bin/ccstat ~/.local/bin/ccstat`.

**Windows (PowerShell)**

```powershell
cargo install --git https://github.com/tayiorbeii/token-stats --locked ccstat
# or: git clone https://github.com/tayiorbeii/token-stats.git; Set-Location token-stats; cargo install --path . --locked

ccstat --version     # installed to $env:USERPROFILE\.cargo\bin\ccstat.exe
ccstat quota
```

### Provider credentials

**macOS / Linux**: add to `~/.zshrc` or `~/.bashrc`:

```bash
export ZAI_API_KEY="..."            # Z.ai Coding Plan (optional)
export CCSTAT_SERVE_TOKEN="..."     # Bearer token for `ccstat serve` (optional)
```

**Windows**:

```powershell
setx ZAI_API_KEY "..."
setx CCSTAT_SERVE_TOKEN "..."
```

Codex sessions and the `agy` CLI are found automatically when they are installed.

### Install the plugins

Clone the repo first. The plugins call the `ccstat` binary you installed above.

**Pi Coding Agent** (macOS, Linux, Windows):

```bash
pi install ./integrations/pi-tokenmaxx
pi list                       # check that it is registered
```

Then use `/quota`, `/quota --fresh`, `/quota zai`, or `/quota --alerts` inside Pi.

**Herdr TUI** (macOS / Linux):

```bash
herdr plugin install tayiorbeii/token-stats/integrations/herdr-tokenmaxx
# or, from a clone:
herdr plugin link ./integrations/herdr-tokenmaxx
```

Copy the snippets from [`config.example.toml`](./integrations/herdr-tokenmaxx/config.example.toml) into `~/.config/herdr/config.toml`. Include `[ui.toast] delivery = "herdr"`, because Herdr turns toasts off by default. Then run `herdr server reload-config`. On Windows, use WSL or the Herdr Desktop mod; see the [plugin README](./integrations/herdr-tokenmaxx/README.md#windows-notes).

**Herdr Desktop**:

```bash
# macOS / Linux
./integrations/herdr-desktop-tokenmaxx/install.sh --with-layout
herdr-app do layout.switch '{"name":"main-tokenmaxx"}'
```

For Windows PowerShell steps, see the [mod README](./integrations/herdr-desktop-tokenmaxx/README.md#windows-powershell).

**T3 Code**:

```bash
ccstat serve --bind 127.0.0.1:8787
```

Then add an `http` usage-limit source pointing at `http://127.0.0.1:8787/v1/quota-accounts` in **Settings → Providers**. To get the in-thread dashboard, also register `ccstat mcp` as an MCP server. See the [T3 Code README](./integrations/t3-code/README.md) for background services on macOS (launchd), Linux (systemd), and Windows.

---

## Quota commands

```bash
ccstat quota                              # table of every window: % left, reset countdown, pacing state
ccstat quota --no-cache                   # skip the cache and fetch live data
ccstat quota --provider zai               # one provider: codex | antigravity | zai | cliproxy | claude | omp
ccstat quota --statusline                 # one line (≤ 78 chars) for status bars
ccstat quota --json                       # full snapshot as JSON (schema_version 1)
ccstat quota --alerts-only                # new alerts only (cooldown applies; posts the webhook if one is configured)
ccstat quota --alerts-only --no-cooldown --no-webhook   # all current alerts, no side effects
ccstat quota --watch --interval 300       # keep checking and send webhooks for new alerts

ccstat quota prompt                       # kickoff prompt naming the windows worth spending now
ccstat quota prompt edit                  # edit its template in $VISUAL / $EDITOR
ccstat quota prompt show | path | reset   # print the template, print where it lives, restore the default
ccstat quota prompt set --text "..."      # save a template (or pass a file, or pipe it on stdin)

ccstat serve --bind 127.0.0.1:8787 [--token-env VAR] [--alert-interval 300]
ccstat mcp [--config path/to/config.toml]
```

### The kickoff prompt

The kickoff prompt is the message you paste into an agent when a quota window has spare capacity. Its template is one file, `tokenmaxx-prompt.md`, next to `config.toml`. Pi, Herdr Desktop and the Herdr TUI plugin all read and edit that same file, so a change made in one shows up in the others. In the template, `{{targets}}` becomes one line per window worth spending, for example:

```text
- claude (default/7d · fable): 96% left, resets in 10h 41m (+89% surplus) — Push flagship / fast mode
```

Without `{{targets}}` the template is used word for word. An empty template, or `ccstat quota prompt reset`, brings back the default.

Upstream usage reports are unchanged: `ccstat daily`, `weekly`, `monthly`, `session`, `blocks`, `watch`, `statusline`, `ccstat <provider> <report>`, and `ccstat all <report>`. See `ccstat --help` or the [upstream README](https://github.com/hydai/ccstat#readme).

## Configuration

Quota settings are optional. Put them in `config.toml` (paths below) or pass `--config <path>`:

```toml
[quota]
cache_ttl_secs = 60

[quota.zai]
api_key_env = "ZAI_API_KEY"

[quota.cliproxy]
# import_t3_settings = true   # read CLIProxyAPI hubs from T3 Code settings (read-only)
# [[quota.cliproxy.hubs]]
# label = "home"
# url = "http://127.0.0.1:8317"
# management_key_env = "CLIPROXY_MANAGEMENT_KEY"

[quota.claude]
auto_oauth = true              # use the real usage API whenever a Claude Code login is found
# use_oauth_api = true         # require the API (report an error if no token is found)
fallback_local_blocks = true   # without a login, estimate the 5-hour block from local logs

[quota.omp]
# enabled = true               # opt-in (default false); skipped silently when omp is not installed
# binary_path = "/path/to/omp" # or set CCSTAT_OMP_BIN; relative paths resolve against the cwd, not PATH
# timeout_secs = 20

[quota.alerts]
cooldown_secs = 1800
# webhook_url = "http://127.0.0.1:3773/api/hooks/<taskId>/<token>"
# webhook_secret_env = "T3_TOKENMAXX_WEBHOOK_SECRET"

[quota.t3code.provider_instance_map]   # which T3 provider instance each provider maps to (for ccstat serve)
codex = "codex"
claude = "claudeAgent"
```

### Where files live

| Item | macOS | Linux | Windows |
|---|---|---|---|
| Config | `~/Library/Application Support/ccstat/config.toml` | `~/.config/ccstat/config.toml` | `%APPDATA%\ccstat\config.toml` |
| Cache and alert state | `~/Library/Caches/ccstat/` | `~/.cache/ccstat/` | `%LOCALAPPDATA%\ccstat\` |
| Claude logs | `~/.claude/` | `~/.claude/` | `%APPDATA%\Claude\` |
| Codex sessions | `~/.codex/sessions/` | `~/.codex/sessions/` | `%USERPROFILE%\.codex\sessions\` |
| Pi sessions | `~/.pi/agent/sessions/` | `~/.pi/agent/sessions/` | `%USERPROFILE%\.pi\agent\sessions\` |
| oh-my-pi sessions | `~/.omp/agent/sessions/` | `~/.omp/agent/sessions/` | `%USERPROFILE%\.omp\agent\sessions\` |
| Hermes databases (optional, `hermes` feature) | `~/.hermes/state.db`, `~/.hermes/profiles/*/state.db` | `~/.hermes/state.db`, `~/.hermes/profiles/*/state.db` | `%LOCALAPPDATA%\hermes\state.db`, `%LOCALAPPDATA%\hermes\profiles\*\state.db` (or the legacy `%USERPROFILE%\.hermes`) |

### Environment variables

| Variable | Purpose |
|---|---|
| `ZAI_API_KEY` | Z.ai Coding Plan quota |
| `CCSTAT_SERVE_TOKEN` | Bearer token that protects the `/v1/*` routes of `ccstat serve` |
| `CCSTAT_OMP_BIN` | Exact path to the `omp` binary for the opt-in oh-my-pi provider (relative paths resolve against the cwd) |
| `CCSTAT_BIN` | Path to `ccstat` for the Pi, Herdr, and T3 plugins. Without it they look on `PATH`; the Pi plugin also checks `~/.cargo/bin` and `~/.local/bin` |
| `T3_TOKENMAXX_WEBHOOK_URL` / `T3_TOKENMAXX_WEBHOOK_SECRET` | Target and signing secret for the T3 alert helper |
| `CLAUDE_DATA_PATH`, `CODEX_HOME`, `OPENCODE_DATA_DIR`, `AMP_DATA_DIR`, `PI_AGENT_DIR`, `OMP_AGENT_DIR`, `HERMES_HOME` | Override where provider data is read from (same as upstream, plus `OMP_AGENT_DIR` for oh-my-pi; OMP's `PI_CODING_AGENT_DIR` is not read, so set `OMP_AGENT_DIR` if you relocated OMP; `HERMES_HOME` only matters with the `hermes` feature) |
| `RUST_LOG` | Log level, e.g. `RUST_LOG=ccstat=debug` |

`ccstat mcp` and `ccstat serve` write logs only to stderr. Credentials are never printed, cached, or included in webhook payloads.

### Adding a CLIProxyAPI hub

1. Use the hub's **management key**: the `remote-management.secret-key` from the CLIProxyAPI `config.yaml`. A client API key (the one agents use as `ANTHROPIC_AUTH_TOKEN` or `OPENAI_API_KEY`) won't work; the hub answers `401 invalid management key`.
2. Add the hub to `config.toml` (paths above). For GUI-launched apps like Herdr Desktop, put the key inline, because on macOS they don't see shell exports. Then restrict the file:

   ```toml
   [quota.cliproxy]
   enabled = true

   [[quota.cliproxy.hubs]]
   label = "home"
   url = "https://hub.example:8317"
   api_version = "auto"     # or "v0" / "v8" if you know it
   management_key = "..."   # or management_key_env = "VAR" for terminal-only use
   ```

   ```bash
   chmod 600 "$HOME/Library/Application Support/ccstat/config.toml"   # macOS
   chmod 600 ~/.config/ccstat/config.toml                             # Linux
   ```

   On Windows, `%APPDATA%` is already private to your user account.

3. Check it with `ccstat quota --provider cliproxy --no-cache`. Each account on the hub becomes a `cliproxy:<label>:<account>` row.

`import_t3_settings = true` picks up hubs from T3 Code only when their key is stored in plaintext. T3 keeps keys in its own secret store, so those hubs are skipped; add them here instead.

Keep `config.toml` out of any git checkout.

### oh-my-pi account labels

The oh-my-pi provider is opt-in (`[quota.omp] enabled = true`). Each oh-my-pi login becomes rows with `account = "<upstream>-<suffix>"`, for example `anthropic-98` or `github-copilot-48`. Upstream names can contain dashes, but the suffix never does, so split at the **last** dash to recover the upstream. The suffix comes from oh-my-pi's `credentialId`:

| `credentialId` | Suffix |
|---|---|
| Number written as digits only, up to 18446744073709551615 (`u64::MAX`) | The number in decimal (`98`) |
| String of at most 64 ASCII letters, digits, and `_`, not shaped like another row's suffix | The string unchanged (`work_1`) |
| Any other string (empty, longer than 64 characters, containing `-`, spaces, non-ASCII, ..., or shaped like another row's suffix: a number, `o` + digits, or `h`/`n` + 16 hex digits) | `h` + the 16 lowercase hex digits of the 64-bit FNV-1a hash of the string, so `a-b` and `ab` stay distinct |
| Any other number (negative, fractional, exponent form such as `1e2`, or past `u64::MAX`) | `n` + the same 16-digit hash of the number exactly as written in the JSON, so the number `-5` never matches the string `"-5"` and `18446744073709551616` never matches `18446744073709551617` |
| Missing, `null`, `true`/`false`, an object or an array | `o` + the position of the login among that upstream's logins with limits (`o1`, `o2`, ...), so it never collides with a numeric id. Positions shift if an earlier login of the same upstream gains or loses limits |

The rows never overlap: a string id that looks like a number, an ordinal, or a hash is itself hashed.

When PATH and home-directory discovery look for `omp`, they accept only regular files the current user can execute (Unix, checked with effective ids where supported). Errors from `omp` report its exit status and byte counts, never its stderr, payload text, or the configured binary path. One run yields at most 512 quota rows. Text copied from its output is capped at 128 characters; identifying fields (upstream, limit id, tier) that run longer become a prefix plus `_h` and a 16-digit hash of the full value, so they stay distinct; a 128-character value that already ends in that shape is hashed too, so it cannot pose as another value's shortened form. A window whose reported duration is implausible (over 366 days) gets no length and a ` (?)` label, so it never counts as weekly.

Row ids, which key alert cooldowns, come from oh-my-pi's limit ids. A limit without one is named after its window or limit label, else its duration. Two unlabelled windows with one duration are told apart by an ordinal (`~2`), which can move between them when one of them disappears. A tier cap is grouped under its tier (so it does not block the whole account) when its id, or without an id one of its labels, ends in `:<tier>`.

On Unix, `omp` runs in its own process group, and a timeout or oversized output kills that whole group. A process that moves itself into another group or session (for example with `setsid`) escapes the cleanup. The group is also killed when a fetch is cancelled, for example when `ccstat serve` shuts down during a background refresh. This cleanup requires ccstat to be the only process that reaps its children for the whole run; embedding ccstat in a host that reaps child processes itself (for example by ignoring `SIGCHLD`) is unsupported. On Windows only the direct child is killed, so a `.cmd` wrapper can leave processes running.

Turning `[quota.omp] enabled` off hides OMP rows from the next `ccstat quota` run, including rows served from the snapshot cache. The snapshot file on disk keeps the old OMP rows until the next unfiltered fresh fetch overwrites it (after the cache TTL), so tools that read that file directly may show them until then. Run `ccstat quota --no-cache` to rewrite it immediately. That works only while `cache_ttl_secs` is above 0; with caching disabled, nothing rewrites the file, so delete the old snapshot by hand.

---

## Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test --workspace

node --test integrations/herdr-tokenmaxx/test/tokenmaxx.test.mjs
node --test integrations/herdr-desktop-tokenmaxx/test/quota-logic.test.mjs
node --test integrations/t3-code/test/t3-tokenmaxx-alert.test.mjs
(cd integrations/pi-tokenmaxx && tsc --noEmit -p tsconfig.json && bun test ./test/pi-tokenmaxx.test.ts)
herdr-app check ./integrations/herdr-desktop-tokenmaxx      # if Herdr Desktop is installed
```

### Layout

- `src/`: the CLI (`quota`, `serve`, and `mcp` commands, plus the upstream reports)
- `crates/ccstat-quota`: provider adapters, pacing engine, cache, alert store, HTTP server
- `crates/ccstat-mcp`: MCP server and the MCP App HTML renderer
- `crates/ccstat-terminal`: tables, statusline, and quota output
- `crates/ccstat-core`, `ccstat-pricing`, `ccstat-provider-*`: upstream core, pricing, and usage loaders
- `integrations/`: the Pi, Herdr TUI, Herdr Desktop, and T3 Code plugins
- `docs/research/tokenmaxx-display-alert-plugins/`: research notes, with sources, behind the plugin design

## License and credits

MIT. See [LICENSE](LICENSE).

- [hydai/ccstat](https://github.com/hydai/ccstat): the upstream project this fork builds on
- [ccusage](https://github.com/ryoppippi/ccusage): the TypeScript tool that inspired ccstat
- [LiteLLM](https://github.com/BerriAI/litellm): model pricing data
