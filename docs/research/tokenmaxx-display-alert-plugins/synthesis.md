# Research Synthesis: Display & Tokenmaxx Alert Plugins for Herdr TUI, Herdr Desktop, and T3 Code

This synthesis combines:
- External source-anchored research run [`run_choose_herdr_t3_source_backed_1796977634855_f72faa46`](./research.md) (`research-orchestrator` in `--mode octocode`, exit code `2` partial: 4/5 questions satisfied, 19/32 searches, 143/150 reads, pinned SHAs in [`evidence.json`](./evidence.json)).
- Direct local inspection of `herdr` `v0.9.1` source & docs (`/Users/taylor/Documents/Projects/03-tools/herdr`), Herdr Desktop `v0.1.21` (`dev.herdr.app`, `/Applications/Herdr.app` + `~/.config/herdr-app/{herdr.d.ts,AGENTS.md,layouts/main.json,mods/toast/main.js}`), and T3 Code Nightly `0.1.15-nightly.20261207.5864` (`app.asar`).

---

## 1. Supported Claims

### 1.1 Herdr TUI (`herdr` 0.9.1 / 0.9.5)
- **Plugin manifest (`herdr-plugin.toml`)**: Parses root fields (`id`, `name`, `version`, `min_herdr_version`, optional `description`, `platforms`) plus six array-of-tables sections (`[[build]]`, `[[startup]]`, `[[actions]]`, `[[events]]`, `[[panes]]`, `[[link_handlers]]`). (`https://github.com/herdrdev/herdr/blob/v0.9.1/src/app/api/plugins/manifest.rs#L12-L96`; `/Users/taylor/Documents/Projects/03-tools/herdr/docs/versions/0.9.1/website/src/content/docs/plugins.mdx:101`).
- **Event hooks & contexts**: Action contexts allow `global`, `workspace`, `tab`, `pane`, `selection` (`src/api/schema/plugins.rs#L345-L360`). Event hooks allow workspace/worktree/tab/pane lifecycle events such as `workspace.created` (`src/api/schema/events.rs#L286-L309`). `[[startup]]` hooks run after session restore and socket readiness (`plugins.mdx:233`).
- **`[ui] tab_bar_right` format & constraints**: Available since Herdr `0.8.2` (`CHANGELOG.md#L127-L133`). MUST be an array of tagged entries (e.g. `{ type = "command", command = "...", interval_seconds = 15, timeout_seconds = 3 }`), NOT a bare string (`src/config/tab_bar.rs#L3-L40`; `configuration.mdx:299`). Commands execute via `/bin/sh -lc`, ANSI sequences are stripped/sanitized, text is capped at **80 characters**, non-zero/timeout/empty output clears the segment, and the renderer drops the status area when tab strip width is tight (`src/client/shell/tabs.rs#L243-L289`).
- **Sidebar & pane metadata tokens**: `herdr workspace report-metadata <ID> --source plugin:... --token quota="..." --ttl-ms 90000` (and `pane.report_metadata`) expose custom `$token` values renderable in `[ui.sidebar.spaces]` / `[ui.sidebar.agents]` with style matching (`equals`, `starts_with`, `fg`, `bold`, `dim`) (`configuration.mdx:351`; `socket-api.mdx:754`; `https://github.com/herdrdev/herdr/blob/fc0f99a5c54e40e60270c4f91c20ebaef03bb924/src/config.rs#L32`).
- **Popup panes**: `placement = "popup"` accepts fixed integer dimensions or percentages such as `"82%"` / `"78%"` (`src/cli/plugin.rs#L678-L688`; `plugins.mdx:285`).
- **Notifications (`herdr notification show` / `notification.show`)**:
  - Socket request/CLI maps `title` (required, sanitized to 80 chars) and optional `body` (sanitized to 240 chars, rendered single-line), `position` (`top-left`, `top-right`, `bottom-left`, `bottom-right`), and `sound` (`none`, `done`, `request`). (`socket-api.mdx:359`; `src/cli/notification_bindings.rs#L29-L35`; `src/client/shell/notifications.rs#L180-L204`).
  - Rate-limited at **1 second**, lasts 5s in-app, respects `ui.toast.delivery` (`off` by default; `herdr`, `terminal`, or `system` via `terminal-notifier` / `osascript`), and returns structured JSON `{ id, result: { type: "notification_show", shown: bool, reason: string } }` — where CLI still exits `0` even when `shown == false` (`disabled`, `busy`, `rate_limited`, `no_foreground_client`) (`src/server/headless/notifications.rs#L244-L311`; `src/app/api.rs#L20`; `src/cli.rs#L745-L752`).

### 1.2 Herdr Desktop (`Herdr.app` v0.1.21, `dev.herdr.app`)
- **Separate runtime & IPC**: Herdr Desktop runs its own control socket (`$HERDR_APP_HOME/herdr-app.sock`, `herdr-app do <cmd>`, `herdr-app status`, `herdr-app check <mod-dir>`) and `hc` core socket (`~/.local/state/herdr-core/`), completely independent of TUI `herdr.sock` and `~/.config/herdr/plugins/` (`https://github.com/herdrdev/herdr-app/blob/v0.1.21/src/control.rs#L1-L53`; `/Users/taylor/.config/herdr-app/AGENTS.md:21`).
- **Native GPUI Mod API (`~/.config/herdr-app/mods/<name>/`)**:
  - `mod.json` declares `place` (`left|right|top|bottom|none`), optional `title`, `focusable`, `overlay` (`{ kind: "dialog"|"popup"|"window", width, height }`), and `palette` entries (`AGENTS.md:1118-1142`; `window.rs#L5914-L5917`).
  - `main.js` default-exports a class extending `View` from `"gpui-kit"`, using `v_flex`/`h_flex` from `"gpui-base"`, and host functions from `"herdr"` (`exec`, `readTextFile`, `home`, `theme`, `props`, `checking`, `window`, `notify`, `playSound`, `setBadge`, `openOverlay`, `closeOverlay`, `run`, `nextCommand`) (`/Users/taylor/.config/herdr-app/herdr.d.ts:10-564`).
  - `checking()` returns `true` during `herdr-app check <dir>`, where `init()` executes — side effects (spawns, `exec`, timers, file writes) must be guarded (`herdr.d.ts:23-25`; `AGENTS.md:1226-1229`).
  - **Sidebar / Chrome Embedding**: Layouts in `~/.config/herdr-app/layouts/*.json` compose `column`/`row`/`block` nodes with `{ "mod": "<name>", "props": { ... } }`; `main.json` defines `sidebar-top`, `sidebar-lists` (`spaces`, `agents`), and `sidebar-footer` (`main.json:219-290`; `AGENTS.md:261,1161-1176`). Shipped layouts reset on app launch, so personal placement uses a cloned layout (`layout.clone`).
  - **In-app Toasts, Sound, & Dock Badge**: `notify({ title, body?, level?: "info"|"success"|"warning"|"error", timeout?, action?: { name, args } })` displays a bottom-right clickable overlay (`mods/toast/main.js:11-48`; `herdr.d.ts:486-493`; `mods.rs#L1586-L1591`). `playSound("done" | "blocked")` plays attention sounds (`herdr.d.ts:53`). `setBadge(text | null)` updates the macOS Dock icon badge globally (last writer wins, `herdr.d.ts:357`).
  - **CLI wakeup**: `herdr-app do <mod>.<command>` dispatches `<command>` (without args) to `nextCommand()` of every **shown** copy of `<mod>` (`window.rs#L3305-L3313`; `mods.rs#L986-L999`).

### 1.3 T3 Code Nightly (`0.1.15-nightly.20261207.5864` & `pingdotgg/t3code`)
- **Native `usageLimitSources` HTTP adapter**:
  - Config schema allows `kind: "cliproxy" | "http"`, `label?`, `url`, `managementKey`, `enabled` (`apps/server/src/usage/UsageLimitSources.ts#L216-L286`; Nightly `main.cjs:34040`).
  - Server polls every ~60s (`GET`, `Accept: application/json`, optional `Authorization: Bearer <managementKey>`, no redirects, 10s timeout, 1 MiB cap) expecting JSON `{ version: 1, accounts: [{ id, label, providerInstanceId?, windows: [{ id, kind: "session"|"weekly"|"monthly"|"other", label, usedPercent, resetsAt? }] }] }` (`main.cjs:42087`).
  - Renders inside the **Usage Dialog** (`UsageLimitsSection`, `UsageLimits.tsx#L397-L435`; Nightly `UsageAccessDialog-*.js`) and per-thread **Usage Limits** panel when `threadDetailsUsageEnabled` is enabled and `providerInstanceId` matches the thread's provider instance (`ThreadRouteView-*.js`).
- **Native MCP Apps host (`ui://...`)**:
  - MCP tools declaring `_meta.ui.resourceUri` (or `_meta["ui/resourceUri"]`) starting with `ui://` and an HTML resource (`mimeType: "text/html;profile=mcp-app"`, `<5 MiB`, `_meta.ui.csp`) render inline inside Claude-driver T3 threads when capabilities (`mcp_tool_ui_meta_v1`, `mcp_read_resource_v1`, `mcp_call_result_not_for_model_v1`) are active, with host CSS theme variables (`--chart-1`..`--chart-5`, `--warning`), `callTool`, `ui/open-link`, and `ui/notifications/size-changed` bridge support (`runtimeLayer-*.mjs` `McpAppSnapshot`, `collapsible-*.js`).
- **Webhook Scheduled Tasks & Deep Links**:
  - `ScheduledTaskService` exposes `POST http://127.0.0.1:3773/api/hooks/<taskId>/<token>` locally (and `${relayUrl}/v1/hooks/<tunnel>/<taskId>/<token>` via T3 Connect) supporting signature verification, `filters` (`body.*`, `headers.*`, `query.*`), and `dedupe.coalesceKey` (`https://github.com/pingdotgg/t3code/blob/9077b8374bb4c98568042239f2dec4fe78589396/apps/server/src/scheduledTasks/ScheduledTaskService.ts#L492`; Nightly `src-CGlg2PDZ.mjs`). Scheduled task runs surface native T3 thread completion/approval desktop notifications & badge counts (`apps/web/src/threadNotifications.ts#L81`).
  - Registered URL schemes `t3code://` / `t3code-dev://` open prefilled drafts (`t3code://new?prompt=<≤8000 chars>&provider=<driver>&model=<slug>&repo=<url|path>`, showing a confirmation toast without auto-sending) (`main.cjs:123098-123125`; `promptLinks-*.js`).
- **CLIProxyAPI (`router-for-me/CLIProxyAPI`)**:
  - Management `FetchCredentialQuota` handler (`internal/api/handlers/management/plugin_quota.go#L60-L111`) is a pull-only HTTP endpoint; it does not include a built-in threshold push/alert webhook plugin.

---

## 2. Leads / Unverified Signals

- `UNUserNotificationCenter` symbol appears in `/Applications/Herdr.app/Contents/MacOS/Herdr` (vendored `system_notifications.rs#L55-L98` in `herdr-app`), while `AGENTS.md:343` suggests invoking an external notifier via `exec` for OS-level alerts. No public Herdr Desktop JS mod API or socket RPC directly invokes macOS Notification Center.
- In T3 Code, Codex schemas mention `McpAppDisplayMode`, whereas only Claude drivers were observed calling `McpAppSnapshot` end-to-end.
- Deep link `provider=` query handling lowercases/trims the value; whether T3 resolves driver kinds (`codex`) vs specific `providerInstanceId` (`codex_...`) was not tested against a live window click.
- T3 Code Beta `0.1.5` includes `usageLimitSources` / MCP Apps / scheduled tasks in settings schema, but lacks `quotaAccounts` HTTP quota rendering present in Nightly `0.1.15`.

---

## 3. Gaps & Platform Limitations

- **Herdr TUI (`0.9.1`)**:
  - `tab_bar_right` strictly caps command output at **80 chars** and requires array-of-tables syntax (the baseline `config.example.toml` string format fails to parse, and `maxLen = 96` exceeded 80 chars).
  - `herdr notification show` has no severity field, no click target, and a 1s rate limit; `ui.toast.delivery` defaults to `"off"`. Sequential multi-alert bursts can be dropped or rate-limited unless coalesced, and checking `result.shown === true` is required because CLI exits `0` even when suppressed.
- **Herdr Desktop (`0.1.21`)**:
  - Window was closed (`Connection refused`) during inspection, so verification relies on offline `herdr-app check <mod-dir>` + bundled `herdr.d.ts`/`AGENTS.md` + shipped mod source audit (`toast/main.js`, `sheet-side/main.js`, `workspace-status/main.js`).
  - Mod `notify()` shows in-app bottom-right overlays only; alerting when the Desktop window is closed requires an explicit OS notification path (`terminal-notifier` / `osascript`).
  - `herdr-app do <mod>.<cmd>` forwards only to **shown** copies and drops JSON arguments, so snapshot files/caches must carry the state.
- **T3 Code**:
  - Has **no third-party JS plugin/extension loader**, no custom status-bar/sidebar widget API, and no unauthenticated external notification RPC.
  - Native HTTP `usageLimitSources` displays **text rows** without pacing progress bars or surplus indicators unless surfaced via labels or via MCP Apps (`ui://ccstat/quota`) inside threads.
  - Baseline `integrations/t3-code/README.md` documented `/webhooks/<token>` (missing `<taskId>`), whereas real T3 Code Nightly routes webhooks at `/api/hooks/<taskId>/<token>` (local) or `/v1/hooks/<tunnel>/<taskId>/<token>` (T3 Connect).

---

## 4. Resulting Architecture Decisions

1. **Harden `integrations/herdr-tokenmaxx/` (Herdr TUI 0.9.1+)**:
   - Fix `config.example.toml` (`tab_bar_right` array syntax, `[ui.toast] delivery = "herdr"`, optional `[ui.sidebar.spaces]` `$quota` styling).
   - Add `sync-sidebar`, cache-first `statusline` (`<= 78` chars with stale fallback and dynamic reset countdowns), burst-coalesced `notify` parsing `result.shown`/`reason`, independent `herdr-tui-alerts.json` deduplication using `--no-cooldown --no-webhook`, responsive popup `%` sizing, monotonic dashboard refresh sequencing, and abortable `watch` sleeps.
2. **Add native Herdr Desktop GPUI Mod (`integrations/herdr-desktop-tokenmaxx/`)**:
   - Ship `mod.json`, `quota-logic.js` (unit-tested pure pacing/toast/countdown/prompt helpers), and GPUI `main.js` supporting compact sidebar embed (`view: "sidebar"`) + full interactive overlay (`view: "overlay"`), `checking()` guard, `window()?.visible` gating, clickable `notify()` toasts opening the overlay, opt-in Dock badge, clipboard kickoff prompt copy, `layout-snippet.json`, and non-destructive `install.sh` + `herdr-app check` verification.
3. **Add Native T3 Code Nightly Trio (`ccstat serve` + `ccstat mcp` UI App + `integrations/t3-code/` alert helper)**:
   - Implement `ccstat serve` (`GET /v1/quota-accounts` matching T3 `HttpQuotaResponse`, optional Bearer auth, `?provider=`/`?no_cache=1`, optional background webhook loop) for native T3 Usage Dialog & Thread Details display.
   - Upgrade `ccstat mcp` with MCP App HTML resource (`ui://ccstat/quota`, `text/html;profile=mcp-app`) attached via `_meta.ui.resourceUri` on `ccstat_quota` and `ccstat_alerts`, featuring live countdowns, pacing bars, copyable kickoff prompt, and `t3code://new?...` deep link.
   - Fix `integrations/t3-code/README.md` webhook paths, add `usage-limit-source.example.json` + LaunchAgent plist, and add `t3-tokenmaxx-alert.mjs` supporting verified `/api/hooks/<taskId>/<token>` delivery (with optional HMAC signing & T3-owned cooldown state) plus `t3code://new` deep-linked OS notifications.
