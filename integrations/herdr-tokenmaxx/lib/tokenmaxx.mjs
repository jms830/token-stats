import { execFile, spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

export const VALID_POSITIONS = new Set([
  "top-left",
  "top-right",
  "bottom-left",
  "bottom-right",
]);

export const VALID_SOUNDS = new Set(["auto", "none", "done", "request"]);

/** Herdr TUI `tab_bar_right` truncates at 80 characters; stay strictly below 80. */
export const MAX_HERDR_STATUSLINE_LEN = 78;
export const MAX_HERDR_TITLE_LEN = 80;
export const MAX_HERDR_BODY_LEN = 240;
export const MAX_HERDR_SIDEBAR_TOKEN_LEN = 48;
export const DEFAULT_COOLDOWN_SECS = 1800;

/** Resolve `ccstat` executable path (`CCSTAT_BIN` env override or PATH lookup). */
export function resolveCcstatBin(env = process.env) {
  const override = env.CCSTAT_BIN?.trim();
  return override || "ccstat";
}

/** Resolve `herdr` executable path (`HERDR_BIN_PATH` env override or PATH lookup). */
export function resolveHerdrBin(env = process.env) {
  const override = env.HERDR_BIN_PATH?.trim();
  return override || "herdr";
}

/** Resolve `herdr-app` executable path (`HERDR_APP_BIN` env override or PATH lookup). */
export function resolveHerdrAppBin(env = process.env) {
  const override = env.HERDR_APP_BIN?.trim();
  return override || "herdr-app";
}

/** Resolve cached snapshot path written by `ccstat quota` (matching Rust `dirs::cache_dir()`). */
export function resolveQuotaCachePath(
  env = process.env,
  platform = process.platform,
) {
  const override = env.CCSTAT_QUOTA_CACHE_PATH?.trim();
  if (override) {
    return override;
  }
  const xdg = env.XDG_CACHE_HOME?.trim();
  if (xdg) {
    return path.join(xdg, "ccstat", "quota-snapshot.json");
  }
  const home = env.HOME?.trim() || env.USERPROFILE?.trim() || os.homedir();
  if (platform === "darwin") {
    return path.join(home, "Library", "Caches", "ccstat", "quota-snapshot.json");
  }
  if (platform === "win32") {
    const localAppData =
      env.LOCALAPPDATA?.trim() || path.join(home, "AppData", "Local");
    return path.join(localAppData, "ccstat", "quota-snapshot.json");
  }
  return path.join(home, ".cache", "ccstat", "quota-snapshot.json");
}

/** Resolve independent Herdr-TUI alert deduplication state path. */
export function resolveTuiAlertStatePath(env = process.env, explicitPath = null) {
  if (explicitPath?.trim()) {
    return explicitPath.trim();
  }
  const envPath = env.HERDR_TOKENMAXX_STATE_PATH?.trim();
  if (envPath) {
    return envPath;
  }
  const pluginStateDir = env.HERDR_PLUGIN_STATE_DIR?.trim();
  if (pluginStateDir) {
    return path.join(pluginStateDir, "tokenmaxx-tui-alerts.json");
  }
  const cacheBase = env.XDG_CACHE_HOME?.trim() || path.join(os.homedir(), ".cache");
  return path.join(cacheBase, "ccstat", "herdr-tui-alerts.json");
}

export function validatePosition(position = "top-right") {
  const normalized = String(position).trim().toLowerCase();
  if (!VALID_POSITIONS.has(normalized)) {
    throw new Error(
      `Invalid notification position "${position}". Expected one of: top-left, top-right, bottom-left, bottom-right.`,
    );
  }
  return normalized;
}

export function validateSound(sound = "auto") {
  const normalized = String(sound).trim().toLowerCase();
  if (!VALID_SOUNDS.has(normalized)) {
    throw new Error(
      `Invalid notification sound "${sound}". Expected one of: auto, none, done, request.`,
    );
  }
  return normalized;
}

/** Execute a subprocess with a strict timeout and bounded buffer. */
export async function runBoundedCommand(
  bin,
  args,
  { timeoutMs = 5000, env = process.env } = {},
) {
  try {
    const { stdout, stderr } = await execFileAsync(bin, args, {
      timeout: Math.max(100, Number(timeoutMs) || 5000),
      maxBuffer: 2 * 1024 * 1024,
      env,
      encoding: "utf8",
    });
    return {
      ok: true,
      code: 0,
      stdout: stdout ?? "",
      stderr: stderr ?? "",
    };
  } catch (err) {
    return {
      ok: false,
      code: typeof err.code === "number" ? err.code : 1,
      stdout: typeof err.stdout === "string" ? err.stdout : "",
      stderr: typeof err.stderr === "string" ? err.stderr : err.message || String(err),
      timedOut: Boolean(err.killed && err.signal === "SIGTERM"),
    };
  }
}

/** Strip ANSI CSI/OSC escape sequences for safe width accounting and notifications. */
export function stripAnsi(text) {
  return String(text ?? "").replace(
    // eslint-disable-next-line no-control-regex
    /[\u001b\u009b][[()#;?]*(?:[0-9]{1,4}(?:;[0-9]{0,4})*)?[0-9A-ORZcf-nqry=><~]/g,
    "",
  );
}

/** Truncate text safely by Unicode code points. */
export function truncateText(text, maxLen) {
  const limit = Math.max(0, Number(maxLen) || 0);
  const chars = Array.from(String(text ?? ""));
  if (chars.length <= limit) {
    return chars.join("");
  }
  if (limit <= 1) {
    return chars.slice(0, limit).join("");
  }
  return `${chars.slice(0, limit - 1).join("")}…`;
}

/** Collapse escape sequences and whitespace to a single line. */
export function sanitizeSingleLine(text) {
  return stripAnsi(text).replace(/\s+/g, " ").trim();
}

/** Sanitize and bound single-line output for Herdr `tab_bar_right`. */
export function formatStatusline(rawOutput, maxLen = MAX_HERDR_STATUSLINE_LEN) {
  const clean = sanitizeSingleLine(rawOutput);
  if (!clean) {
    return "quota: unavailable";
  }
  const bound = Math.max(16, Number(maxLen) || MAX_HERDR_STATUSLINE_LEN);
  return truncateText(clean, bound);
}

/** Map snake_case pacing state into compact tag matching ccstat output. */
export function stateShortTag(state) {
  switch (state) {
    case "push_hard":
      return "PUSH!";
    case "upgrade_tier":
      return "UPGRADE";
    case "on_pace":
      return "OK";
    case "throttle":
      return "THROTTLE";
    case "exhausted":
      return "EMPTY";
    case "blocked":
      return "BLOCKED";
    case "stale":
      return "STALE";
    default:
      return "?";
  }
}

/** Urgency rank matching `PacingState::urgency_rank`. */
export function stateUrgencyRank(state) {
  switch (state) {
    case "push_hard":
      return 5;
    case "exhausted":
      return 4;
    case "throttle":
      return 3;
    case "upgrade_tier":
      return 2;
    case "on_pace":
      return 1;
    default:
      return 0;
  }
}

/** Human-readable kickoff recommendation label matching `SuggestedAction`. */
export function actionLabel(suggestedAction) {
  switch (suggestedAction) {
    case "push_flagship_fast":
      return "Push flagship / fast mode";
    case "upgrade_tier":
      return "Upgrade model tier";
    case "maintain":
      return "Maintain pace";
    case "downgrade_tier":
      return "Step down tier";
    case "switch_provider":
      return "Switch provider";
    default:
      return String(suggestedAction || "Maintain pace");
  }
}

/** Format display countdown from dynamic `resets_at` (preferred) or static `resets_in_secs`. */
export function formatResetCountdown(resetsInSecs, resetsAt = null, nowMs = Date.now()) {
  let secs = null;
  if (resetsAt) {
    const targetMs = Date.parse(resetsAt);
    if (Number.isFinite(targetMs)) {
      secs = Math.trunc((targetMs - nowMs) / 1000);
    }
  }
  if (secs === null && typeof resetsInSecs === "number" && Number.isFinite(resetsInSecs)) {
    secs = Math.trunc(resetsInSecs);
  }

  if (secs === null) {
    return "-";
  }
  if (secs <= 0) {
    return "now";
  }
  if (secs < 3600) {
    return `${Math.floor(secs / 60)}m`;
  }
  if (secs < 86400) {
    const h = Math.floor(secs / 3600);
    const m = Math.floor((secs % 3600) / 60);
    return `${h}h ${m}m`;
  }
  const d = Math.floor(secs / 86400);
  const h = Math.floor((secs % 86400) / 3600);
  return `${d}d ${h}h`;
}

export function renderProgressBar(remainingPct, width = 10) {
  const clamped = Math.max(0, Math.min(100, Number(remainingPct) || 0));
  const filled = Math.round((clamped / 100) * width);
  return `[${"█".repeat(filled)}${"░".repeat(Math.max(0, width - filled))}]`;
}

/**
 * Whether a bucket (or alert) is a local heuristic estimate rather than a real
 * provider quota read, e.g. ccstat's `claude:local:5h` direct-plan block estimate.
 */
export function isEstimateBucket(bucket) {
  if (!bucket) return false;
  return (
    bucket.group === "local-est" ||
    bucket.plan_type === "est" ||
    String(bucket.source || "").endsWith("_estimate") ||
    /:local:/.test(String(bucket.bucket_id || bucket.id || ""))
  );
}

/** Finite 0–100 percentage, or `null` when missing/unknown (never coerced to 0). */
export function clampPctOrNull(value) {
  if (value === null || value === undefined || value === "") return null;
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  return Math.max(0, Math.min(100, n));
}

/** Rounded `NN%` text, or `n/a` when the percentage is unknown. */
export function formatPctText(value) {
  const pct = clampPctOrNull(value);
  return pct === null ? "n/a" : `${Math.round(pct)}%`;
}

/** Sort key where unknown (n/a) percentages rank below every known value. */
function pctSortKey(value) {
  return clampPctOrNull(value) ?? -1;
}

export function shortProviderLabel(bucket) {
  const prov = String(bucket?.provider || "quota");
  const shortProv =
    prov === "antigravity"
      ? "agy"
      : prov === "cliproxy"
        ? "cpa"
        : prov;
  const acct =
    bucket?.account &&
    bucket.account !== "default" &&
    bucket.account !== bucket.provider
      ? `:${bucket.account}`
      : "";
  if (isEstimateBucket(bucket)) return `${shortProv}${acct}/est`;
  // Model-scoped Claude windows (e.g. the Fable weekly limit) get their own tag so
  // they don't read as a second copy of the all-models window.
  const scope =
    prov === "claude" && bucket?.group && bucket.group !== bucket.account
      ? `/${String(bucket.group).split(" · ").pop()}`
      : "";
  return `${shortProv}${acct}${scope}`;
}

function formatProviderDisplay(bucket) {
  const base =
    !bucket.account ||
    bucket.account === "default" ||
    bucket.account === bucket.provider
      ? bucket.provider
      : `${bucket.provider}:${bucket.account}`;
  if (isEstimateBucket(bucket)) {
    return `${base}/est`;
  }
  if (
    bucket.group &&
    bucket.group.trim() &&
    bucket.group !== bucket.account &&
    bucket.group !== bucket.provider
  ) {
    return `${base} (${bucket.group})`;
  }
  return base;
}

function filterBucketsByProvider(snapshot, provider) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  if (!provider || provider === "all") {
    return buckets;
  }
  const target = provider.trim().toLowerCase();
  return buckets.filter((b) => String(b?.provider || "").toLowerCase() === target);
}

/** Check snapshot freshness relative to `stale_after_secs`. */
export function evaluateSnapshotFreshness(snapshot, nowMs = Date.now()) {
  const staleAfterSecs = Math.max(5, Number(snapshot?.stale_after_secs) || 60);
  const generatedMs = Date.parse(snapshot?.generated_at || "");
  if (!Number.isFinite(generatedMs)) {
    return { ageSecs: Number.POSITIVE_INFINITY, fresh: false, stale: true, staleAfterSecs };
  }
  const ageSecs = Math.max(0, (nowMs - generatedMs) / 1000);
  return {
    ageSecs,
    fresh: ageSecs <= staleAfterSecs,
    stale: ageSecs > staleAfterSecs * 3,
    staleAfterSecs,
  };
}

/** Format a <= 78-char compact statusline directly from a `QuotaSnapshot` with dynamic resets. */
export function formatCompactSnapshotStatusline(
  snapshot,
  { provider = null, maxLen = MAX_HERDR_STATUSLINE_LEN, nowMs = Date.now(), forceStale = false } = {},
) {
  const bound = Math.min(
    MAX_HERDR_STATUSLINE_LEN,
    Math.max(16, Number(maxLen) || MAX_HERDR_STATUSLINE_LEN),
  );
  const buckets = filterBucketsByProvider(snapshot, provider)
    .slice()
    .sort((a, b) => {
      const rankDiff = stateUrgencyRank(b?.pacing?.state) - stateUrgencyRank(a?.pacing?.state);
      if (rankDiff !== 0) return rankDiff;
      const pctDiff = pctSortKey(b?.remaining_pct) - pctSortKey(a?.remaining_pct);
      if (pctDiff !== 0) return pctDiff;
      return String(a?.id || "").localeCompare(String(b?.id || ""));
    });

  if (buckets.length === 0) {
    return "quota: none";
  }

  const { stale } = evaluateSnapshotFreshness(snapshot, nowMs);
  const staleSuffix = forceStale || stale ? " [STALE]" : "";
  const budget = Math.max(16, bound - Array.from(staleSuffix).length);

  const segments = buckets.map((b) => {
    const label = shortProviderLabel(b);
    const pct = formatPctText(b.remaining_pct);
    const reset = formatResetCountdown(b.resets_in_secs, b.resets_at ?? null, nowMs);
    const tag = stateShortTag(b.pacing?.state);
    const resetPart = reset !== "-" ? ` (${reset})` : "";
    return `${label} ${b.window_label} ${pct}${resetPart} [${tag}]`;
  });

  let joined = segments[0];
  for (let i = 1; i < segments.length; i += 1) {
    const candidate = `${joined} | ${segments[i]}`;
    if (Array.from(candidate).length <= budget) {
      joined = candidate;
    } else {
      break;
    }
  }

  return `${truncateText(joined, budget)}${staleSuffix}`;
}

/** Format a compact <= 48-char token for Herdr sidebar `$quota`. */
export function formatSidebarQuotaToken(
  snapshot,
  { provider = null, maxLen = MAX_HERDR_SIDEBAR_TOKEN_LEN, nowMs = Date.now() } = {},
) {
  const bound = Math.min(
    MAX_HERDR_SIDEBAR_TOKEN_LEN,
    Math.max(12, Number(maxLen) || MAX_HERDR_SIDEBAR_TOKEN_LEN),
  );
  const buckets = filterBucketsByProvider(snapshot, provider)
    .slice()
    .sort((a, b) => stateUrgencyRank(b?.pacing?.state) - stateUrgencyRank(a?.pacing?.state));
  if (buckets.length === 0) {
    return "quota: none";
  }
  const top = buckets[0];
  const tag = stateShortTag(top.pacing?.state);
  const pct = formatPctText(top.remaining_pct);
  const reset = formatResetCountdown(top.resets_in_secs, top.resets_at ?? null, nowMs);
  const suffix = reset !== "-" ? ` (${reset})` : "";
  const { stale } = evaluateSnapshotFreshness(snapshot, nowMs);
  const staleMark = stale ? "!" : "";
  return truncateText(
    `${tag}${staleMark} ${shortProviderLabel(top)} ${top.window_label} ${pct}${suffix}`,
    bound,
  );
}

function defaultReadFile(filePath) {
  return fs.readFileSync(filePath, "utf8");
}

function defaultWriteFileAtomic(filePath, text) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  const tmp = `${filePath}.${process.pid}.tmp`;
  fs.writeFileSync(tmp, text, "utf8");
  fs.renameSync(tmp, filePath);
}

/** Read and parse a cached `QuotaSnapshot`, returning null if missing or invalid. */
export function readCachedSnapshot(
  cachePath,
  { readFile = defaultReadFile } = {},
) {
  if (!cachePath) {
    return null;
  }
  try {
    const raw = readFile(cachePath);
    if (!raw) {
      return null;
    }
    const parsed = JSON.parse(raw);
    if (!parsed || !Array.isArray(parsed.buckets)) {
      return null;
    }
    return parsed;
  } catch {
    return null;
  }
}

function padRight(text, width) {
  const str = truncateText(text, width);
  const len = Array.from(str).length;
  return len >= width ? str : str + " ".repeat(width - len);
}

function padLeft(text, width) {
  const str = String(text ?? "");
  const len = Array.from(str).length;
  return len >= width ? str : " ".repeat(width - len) + str;
}

/** Render a Herdr popup dashboard frame purely from `ccstat quota --json`. */
export function renderPopupDashboard(
  snapshot,
  { width = 98, statusMessage = "", nowMs = Date.now() } = {},
) {
  const maxWidth = Math.max(72, Number(width) || 98);
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const alerts = Array.isArray(snapshot?.alerts) ? snapshot.alerts : [];
  const errors = Array.isArray(snapshot?.provider_errors)
    ? snapshot.provider_errors
    : [];

  const sourceTag = snapshot?.from_cache ? "cached" : "live";
  const topInsight =
    alerts[0]?.detail ||
    (buckets.length === 0
      ? "No active quota buckets discovered; check configured providers."
      : "All active quota windows are on pace.");

  const lines = [];
  const rule = "─".repeat(maxWidth);
  lines.push(rule);
  lines.push(
    truncateText(
      `ccstat · Tokenmaxx Quota · ${buckets.length} bucket(s) · ${sourceTag} · ${alerts.length} alert(s)`,
      maxWidth,
    ),
  );
  lines.push(truncateText(`Insight: ${topInsight}`, maxWidth));
  lines.push(rule);

  if (buckets.length === 0) {
    lines.push("No quota buckets available.");
  } else {
    const provWidth = Math.min(34, Math.max(22, maxWidth - 52));
    lines.push(
      `${padRight("Provider", provWidth)}  ${padRight("Window", 10)}  ${padRight("Remaining", 19)}  ${padRight("Reset", 8)}  State`,
    );
    lines.push(
      `${"─".repeat(provWidth)}  ${"─".repeat(10)}  ${"─".repeat(19)}  ${"─".repeat(8)}  ${"─".repeat(8)}`,
    );

    for (const b of buckets) {
      const prov = formatProviderDisplay(b);
      const win = b.plan_type ? `${b.window_label} (${b.plan_type})` : b.window_label;
      const known = clampPctOrNull(b.remaining_pct);
      const bar = `${renderProgressBar(known ?? 0, 10)} ${padLeft(formatPctText(known), 4)}`;
      const reset = formatResetCountdown(b.resets_in_secs, b.resets_at ?? null, nowMs);
      const state = stateShortTag(b.pacing?.state);
      lines.push(
        `${padRight(prov, provWidth)}  ${padRight(win, 10)}  ${padRight(bar, 19)}  ${padLeft(reset, 8)}  ${state}`,
      );
    }
  }

  const actionable =
    alerts.length > 0
      ? alerts.map((a) => ({
          state: a.state,
          action: a.suggested_action,
          detail: a.detail,
        }))
      : buckets
          .filter(
            (b) =>
              b.pacing &&
              ["push_hard", "upgrade_tier", "throttle", "exhausted"].includes(
                b.pacing.state,
              ),
          )
          .map((b) => ({
            state: b.pacing.state,
            action: b.pacing.suggested_action,
            detail: b.pacing.recommendation,
          }));

  if (actionable.length > 0) {
    lines.push("");
    lines.push("Recommendations:");
    for (const item of actionable.slice(0, 5)) {
      lines.push(
        truncateText(
          `  • [${stateShortTag(item.state)}] ${actionLabel(item.action)} — ${item.detail}`,
          maxWidth,
        ),
      );
    }
  }

  const creditSeen = new Set();
  for (const b of buckets) {
    if (typeof b.credits_balance === "number" && Number.isFinite(b.credits_balance)) {
      const plan = b.plan_type || "plan";
      const line = `Credits: ${formatProviderDisplay(b)} (${plan}) · ${b.credits_balance.toFixed(2)} remaining`;
      if (!creditSeen.has(line)) {
        if (creditSeen.size === 0) {
          lines.push("");
        }
        creditSeen.add(line);
        lines.push(truncateText(line, maxWidth));
      }
    }
  }

  if (errors.length > 0) {
    lines.push("");
    lines.push("Warnings:");
    for (const err of errors) {
      lines.push(truncateText(`  ! ${err.provider}: ${err.message}`, maxWidth));
    }
  }

  lines.push("");
  lines.push(rule);
  const footer = statusMessage
    ? `[r] refresh  [n] notify alerts  [q] close   | ${statusMessage}`
    : "[r] refresh  [n] notify alerts  [q] close";
  lines.push(truncateText(footer, maxWidth));
  return lines.join("\n");
}

function resolveAlertSound(state, requestedSound) {
  const mode = validateSound(requestedSound);
  if (mode !== "auto") {
    return mode;
  }
  switch (state) {
    case "push_hard":
    case "throttle":
    case "exhausted":
      return "request";
    case "upgrade_tier":
      return "done";
    default:
      return "none";
  }
}

/** Convert a single `TokenmaxxAlert` into bounded `herdr notification show` parameters. */
export function mapAlertToNotification(
  alert,
  { position = "top-right", sound = "auto", nowMs = Date.now() } = {},
) {
  const validPos = validatePosition(position);
  const resolvedSound = resolveAlertSound(alert?.state, sound);
  const tag = stateShortTag(alert?.state);
  const accountSuffix =
    alert?.account &&
    alert.account !== "default" &&
    alert.account !== alert.provider
      ? `:${alert.account}`
      : "";
  const pct = formatPctText(alert?.remaining_pct);
  const estSuffix = isEstimateBucket(alert) ? "/est" : "";
  const title = truncateText(
    sanitizeSingleLine(
      `Tokenmaxx ${tag}: ${alert?.provider || "quota"}${accountSuffix}${estSuffix} ${alert?.window_label || ""} (${pct} left)`,
    ),
    MAX_HERDR_TITLE_LEN,
  );

  const action = actionLabel(alert?.suggested_action);
  const reset = formatResetCountdown(null, alert?.resets_at ?? null, nowMs);
  const resetClause = reset !== "-" ? ` (resets in ${reset})` : "";
  const detail = sanitizeSingleLine(alert?.detail || alert?.headline || "");
  const body = truncateText(
    detail
      ? `Action: ${action}${resetClause} — ${detail}`
      : `Action: ${action}${resetClause}`,
    MAX_HERDR_BODY_LEN,
  );

  const args = [
    "notification",
    "show",
    title,
    "--body",
    body,
    "--position",
    validPos,
    "--sound",
    resolvedSound,
  ];

  return {
    title,
    body,
    position: validPos,
    sound: resolvedSound,
    args,
  };
}

/** Coalesce 1..N actionable alerts into a single rate-limit-safe Herdr notification. */
export function coalesceAlertsToNotification(
  alerts,
  { position = "top-right", sound = "auto", nowMs = Date.now() } = {},
) {
  const validPos = validatePosition(position);
  const sorted = (Array.isArray(alerts) ? alerts : [])
    .slice()
    .sort((a, b) => {
      const rankDiff = stateUrgencyRank(b?.state) - stateUrgencyRank(a?.state);
      if (rankDiff !== 0) return rankDiff;
      return pctSortKey(b?.remaining_pct) - pctSortKey(a?.remaining_pct);
    });

  if (sorted.length === 0) {
    throw new Error("coalesceAlertsToNotification requires at least one alert.");
  }
  if (sorted.length === 1) {
    return mapAlertToNotification(sorted[0], { position: validPos, sound, nowMs });
  }

  const top = sorted[0];
  let resolvedSound = resolveAlertSound(top?.state, sound);
  if (validateSound(sound) === "auto") {
    for (const alert of sorted) {
      const candidate = resolveAlertSound(alert?.state, "auto");
      if (candidate === "request") {
        resolvedSound = "request";
        break;
      }
      if (candidate === "done" && resolvedSound === "none") {
        resolvedSound = "done";
      }
    }
  }

  const topTag = stateShortTag(top?.state);
  const title = truncateText(
    sanitizeSingleLine(
      `Tokenmaxx ${topTag}: ${sorted.length} alerts — ${shortProviderLabel(top)} ${top?.window_label || ""} (${formatPctText(top?.remaining_pct)} left)`,
    ),
    MAX_HERDR_TITLE_LEN,
  );

  const segments = sorted.slice(0, 4).map((a) => {
    const pct = formatPctText(a?.remaining_pct);
    const reset = formatResetCountdown(null, a?.resets_at ?? null, nowMs);
    const resetClause = reset !== "-" ? ` ${reset}` : "";
    return `${stateShortTag(a?.state)} ${shortProviderLabel(a)} ${a?.window_label || ""} ${pct}${resetClause}`;
  });
  const extra = sorted.length > 4 ? ` +${sorted.length - 4} more` : "";
  const body = truncateText(
    sanitizeSingleLine(
      `Action: ${actionLabel(top?.suggested_action)} — ${segments.join(" · ")}${extra}`,
    ),
    MAX_HERDR_BODY_LEN,
  );

  return {
    title,
    body,
    position: validPos,
    sound: resolvedSound,
    args: [
      "notification",
      "show",
      title,
      "--body",
      body,
      "--position",
      validPos,
      "--sound",
      resolvedSound,
    ],
  };
}

/** Summarize top quota status as a single-line quiet toast payload (<= 80/240 chars). */
export function mapSnapshotToSummaryNotification(
  snapshot,
  { position = "top-right", nowMs = Date.now() } = {},
) {
  const validPos = validatePosition(position);
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const alerts = Array.isArray(snapshot?.alerts) ? snapshot.alerts : [];

  if (buckets.length === 0) {
    const title = truncateText("Tokenmaxx: no active quota buckets", MAX_HERDR_TITLE_LEN);
    const body = truncateText(
      "Run `ccstat quota` to verify configured providers.",
      MAX_HERDR_BODY_LEN,
    );
    return {
      title,
      body,
      position: validPos,
      sound: "none",
      args: [
        "notification",
        "show",
        title,
        "--body",
        body,
        "--position",
        validPos,
        "--sound",
        "none",
      ],
    };
  }

  const title = truncateText(
    sanitizeSingleLine(
      alerts.length > 0
        ? `Tokenmaxx: ${alerts.length} alert(s) across ${buckets.length} windows`
        : `Tokenmaxx: ${buckets.length} quota windows on pace`,
    ),
    MAX_HERDR_TITLE_LEN,
  );

  const topLines = buckets
    .slice(0, 4)
    .map((b) => {
      const pct = formatPctText(b.remaining_pct);
      const reset = formatResetCountdown(b.resets_in_secs, b.resets_at ?? null, nowMs);
      return `${shortProviderLabel(b)} ${b.window_label}: ${pct} (${reset}) [${stateShortTag(b.pacing?.state)}]`;
    })
    .join(" · ");

  const rawBody = alerts[0]?.detail ? `${alerts[0].detail} — ${topLines}` : topLines;
  const body = truncateText(sanitizeSingleLine(rawBody), MAX_HERDR_BODY_LEN);

  return {
    title,
    body,
    position: validPos,
    sound: "none",
    args: [
      "notification",
      "show",
      title,
      "--body",
      body,
      "--position",
      validPos,
      "--sound",
      "none",
    ],
  };
}

/** Parse Herdr `notification show` CLI JSON envelope accurately. */
export function parseHerdrNotificationResult(cmdRes) {
  if (!cmdRes?.ok) {
    return {
      shown: false,
      suppressed: false,
      reason: cmdRes?.stderr?.trim() || `herdr notification exit ${cmdRes?.code ?? 1}`,
    };
  }
  const raw = String(cmdRes.stdout || "").trim();
  if (!raw) {
    return {
      shown: false,
      suppressed: true,
      reason: "unverified_output",
    };
  }
  try {
    const parsed = JSON.parse(raw);
    const resultObj = parsed?.result && typeof parsed.result === "object" ? parsed.result : parsed;
    const shown = resultObj?.shown === true;
    const reason =
      typeof resultObj?.reason === "string" && resultObj.reason.trim()
        ? resultObj.reason.trim()
        : shown
          ? "shown"
          : "suppressed";
    return {
      shown,
      suppressed: !shown,
      reason,
    };
  } catch {
    return {
      shown: false,
      suppressed: true,
      reason: "unverified_output",
    };
  }
}

export function loadTuiAlertState(statePath, { readFile = defaultReadFile } = {}) {
  const empty = { schema_version: 1, buckets: {} };
  if (!statePath) {
    return empty;
  }
  try {
    const raw = readFile(statePath);
    if (!raw) {
      return empty;
    }
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || typeof parsed.buckets !== "object") {
      return empty;
    }
    return { schema_version: 1, buckets: { ...parsed.buckets } };
  } catch {
    return empty;
  }
}

export function shouldTriggerTuiAlert(
  alert,
  prevRecord,
  { cooldownSecs = DEFAULT_COOLDOWN_SECS, noCooldown = false, nowMs = Date.now() } = {},
) {
  if (noCooldown || !prevRecord) {
    return true;
  }
  if (stateUrgencyRank(alert?.state) > stateUrgencyRank(prevRecord.state)) {
    return true;
  }
  const prevResetMs = prevRecord.resets_at ? Date.parse(prevRecord.resets_at) : Number.NaN;
  const nextResetMs = alert?.resets_at ? Date.parse(alert.resets_at) : Number.NaN;
  if (Number.isFinite(nextResetMs) && (!Number.isFinite(prevResetMs) || Math.abs(nextResetMs - prevResetMs) > 60_000)) {
    return true;
  }
  const prevAlertMs = prevRecord.alerted_at ? Date.parse(prevRecord.alerted_at) : Number.NaN;
  if (!Number.isFinite(prevAlertMs)) {
    return true;
  }
  return (nowMs - prevAlertMs) / 1000 >= Math.max(1, Number(cooldownSecs) || DEFAULT_COOLDOWN_SECS);
}

/**
 * Whether a fresh cache still has to go through ccstat: a shown window has already
 * reset (ccstat may pick its current twin), or the requested provider has rows ccstat
 * withheld as duplicates of another provider's (only ccstat re-selects for one provider).
 */
export function cacheNeedsCcstat(snapshot, provider = null, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const outlived = buckets.some((b) => {
    const resetMs = Date.parse(b?.resets_at ?? "");
    return Number.isFinite(resetMs) && resetMs <= nowMs;
  });
  if (outlived) return true;
  if (!provider || provider === "all") return false;
  const withheld = Array.isArray(snapshot?.withheld_buckets) ? snapshot.withheld_buckets : [];
  return withheld.some((b) => b?.provider === provider);
}

/** Fetch cache-first compact statusline for Herdr `tab_bar_right` (<= 78 chars). */
export async function runStatuslineFlow({
  execCommand = runBoundedCommand,
  readFile = defaultReadFile,
  ccstatBin = resolveCcstatBin(),
  cachePath = null,
  provider = null,
  maxLen = MAX_HERDR_STATUSLINE_LEN,
  timeoutMs = 2500,
  env = process.env,
  nowMs = Date.now(),
} = {}) {
  const resolvedCache = cachePath || resolveQuotaCachePath(env);
  const cached = readCachedSnapshot(resolvedCache, { readFile });

  if (cached) {
    const freshness = evaluateSnapshotFreshness(cached, nowMs);
    if (freshness.fresh && !cacheNeedsCcstat(cached, provider, nowMs)) {
      return formatCompactSnapshotStatusline(cached, { provider, maxLen, nowMs });
    }
  }

  const args = ["quota", "--statusline"];
  if (provider && provider !== "all") {
    args.push("--provider", provider);
  }
  const res = await execCommand(ccstatBin, args, {
    timeoutMs: Math.min(Number(timeoutMs) || 2500, 3000),
    env,
  });
  if (res.ok && sanitizeSingleLine(res.stdout)) {
    return formatStatusline(res.stdout, Math.min(MAX_HERDR_STATUSLINE_LEN, maxLen));
  }

  if (cached) {
    return formatCompactSnapshotStatusline(cached, {
      provider,
      maxLen,
      nowMs,
      forceStale: true,
    });
  }

  return "quota: unavailable";
}

/** Fetch full JSON snapshot via `ccstat quota --json`. */
export async function fetchQuotaSnapshot({
  execCommand = runBoundedCommand,
  ccstatBin = resolveCcstatBin(),
  provider = null,
  noCache = false,
  timeoutMs = 10000,
  env = process.env,
} = {}) {
  const args = ["quota", "--json"];
  if (provider && provider !== "all") {
    args.push("--provider", provider);
  }
  if (noCache) {
    args.push("--no-cache");
  }
  const res = await execCommand(ccstatBin, args, { timeoutMs, env });
  if (!res.ok) {
    throw new Error(
      `ccstat quota --json failed (exit ${res.code}): ${res.stderr.trim() || "unknown error"}`,
    );
  }
  return JSON.parse(res.stdout);
}

/** Best-effort wake signal to any shown Herdr Desktop `tokenmaxx` mod copy. */
export async function wakeHerdrDesktop({
  execCommand = runBoundedCommand,
  herdrAppBin = resolveHerdrAppBin(),
  command = "tokenmaxx.refresh",
  timeoutMs = 3000,
  env = process.env,
} = {}) {
  return execCommand(herdrAppBin, ["do", command], { timeoutMs, env });
}

/** Escape string safely for AppleScript double-quoted string literal. */
function escapeAppleScriptString(text) {
  return String(text ?? "")
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"');
}

/** Best-effort macOS native notification fallback for when Desktop/TUI toast is hidden. */
export async function dispatchMacOsNotification(
  note,
  {
    execCommand = runBoundedCommand,
    platform = process.platform,
    timeoutMs = 4000,
    env = process.env,
  } = {},
) {
  if (platform !== "darwin") {
    return { ok: false, method: "unsupported_platform" };
  }
  const tn = await execCommand(
    "terminal-notifier",
    [
      "-title",
      note.title,
      "-message",
      note.body,
      "-group",
      "ccstat.tokenmaxx",
    ],
    { timeoutMs, env },
  );
  if (tn.ok) {
    return { ok: true, method: "terminal-notifier" };
  }
  const script = `display notification "${escapeAppleScriptString(note.body)}" with title "${escapeAppleScriptString(note.title)}"`;
  const osa = await execCommand("osascript", ["-e", script], { timeoutMs, env });
  return { ok: osa.ok, method: "osascript", error: osa.ok ? null : osa.stderr };
}

/** Poll `ccstat quota --alerts-only --json --no-cooldown --no-webhook` and dispatch coalesced Herdr alert. */
export async function runNotifyFlow({
  execCommand = runBoundedCommand,
  readFile = defaultReadFile,
  writeFile = defaultWriteFileAtomic,
  ccstatBin = resolveCcstatBin(),
  herdrBin = resolveHerdrBin(),
  herdrAppBin = resolveHerdrAppBin(),
  provider = null,
  noCache = false,
  noCooldown = false,
  cooldownSecs = DEFAULT_COOLDOWN_SECS,
  statePath = null,
  dryRun = false,
  wakeDesktop = false,
  notifyOs = false,
  position = "top-right",
  sound = "auto",
  timeoutMs = 10000,
  env = process.env,
  platform = process.platform,
  nowMs = Date.now(),
} = {}) {
  const validPosition = validatePosition(position);
  const validSound = validateSound(sound);
  const resolvedStatePath = resolveTuiAlertStatePath(env, statePath);

  const args = ["quota", "--alerts-only", "--json", "--no-cooldown", "--no-webhook"];
  if (provider && provider !== "all") {
    args.push("--provider", provider);
  }
  if (noCache) {
    args.push("--no-cache");
  }

  const res = await execCommand(ccstatBin, args, { timeoutMs, env });
  if (!res.ok) {
    return {
      ok: false,
      shown: 0,
      suppressed: 0,
      reason: "ccstat_error",
      dispatched: 0,
      notifications: [],
      alertsEvaluated: [],
      alertsTriggered: [],
      providerErrors: [],
      error: `ccstat failed (exit ${res.code}): ${res.stderr.trim() || "unknown error"}`,
    };
  }

  let parsed;
  try {
    parsed = JSON.parse(res.stdout);
  } catch (err) {
    return {
      ok: false,
      shown: 0,
      suppressed: 0,
      reason: "invalid_json",
      dispatched: 0,
      notifications: [],
      alertsEvaluated: [],
      alertsTriggered: [],
      providerErrors: [],
      error: `Invalid JSON from ccstat: ${err.message}`,
    };
  }

  const candidateAlerts = Array.isArray(parsed?.alerts) ? parsed.alerts : [];
  const providerErrors = Array.isArray(parsed?.provider_errors)
    ? parsed.provider_errors
    : [];

  const tuiState = loadTuiAlertState(resolvedStatePath, { readFile });
  const dueAlerts = candidateAlerts.filter((alert) => {
    const key = alert?.bucket_id || alert?.alert_id;
    return shouldTriggerTuiAlert(alert, tuiState.buckets[key], {
      cooldownSecs,
      noCooldown,
      nowMs,
    });
  });

  if (dueAlerts.length === 0) {
    return {
      ok: true,
      shown: 0,
      suppressed: 0,
      reason: candidateAlerts.length > 0 ? "cooldown" : "none",
      dispatched: 0,
      notifications: [],
      alertsEvaluated: candidateAlerts,
      alertsTriggered: [],
      providerErrors,
      error: null,
    };
  }

  const note = coalesceAlertsToNotification(dueAlerts, {
    position: validPosition,
    sound: validSound,
    nowMs,
  });

  if (dryRun) {
    return {
      ok: true,
      shown: 0,
      suppressed: 0,
      reason: "dry_run",
      dispatched: 0,
      notifications: [note],
      alertsEvaluated: candidateAlerts,
      alertsTriggered: dueAlerts,
      providerErrors,
      error: null,
    };
  }

  const notifyRes = await execCommand(herdrBin, note.args, {
    timeoutMs: 5000,
    env,
  });
  const outcome = parseHerdrNotificationResult(notifyRes);

  if (outcome.shown) {
    const emittedIso = new Date(nowMs).toISOString();
    for (const alert of dueAlerts) {
      const key = alert?.bucket_id || alert?.alert_id;
      if (key) {
        tuiState.buckets[key] = {
          state: alert.state,
          resets_at: alert.resets_at ?? null,
          alerted_at: emittedIso,
        };
      }
    }
    writeFile(resolvedStatePath, `${JSON.stringify(tuiState, null, 2)}\n`);
  }

  if (wakeDesktop) {
    await wakeHerdrDesktop({ execCommand, herdrAppBin, env }).catch(() => {});
  }
  if (notifyOs) {
    await dispatchMacOsNotification(note, { execCommand, platform, env }).catch(() => {});
  }

  return {
    ok: notifyRes.ok,
    shown: outcome.shown ? 1 : 0,
    suppressed: outcome.shown ? 0 : 1,
    reason: outcome.reason,
    dispatched: outcome.shown ? 1 : 0,
    notifications: [note],
    alertsEvaluated: candidateAlerts,
    alertsTriggered: dueAlerts,
    providerErrors,
    error: notifyRes.ok ? null : outcome.reason,
  };
}

/** Poll `ccstat quota --json` and send one quiet summary notification. */
export async function runSummaryFlow({
  execCommand = runBoundedCommand,
  ccstatBin = resolveCcstatBin(),
  herdrBin = resolveHerdrBin(),
  provider = null,
  noCache = false,
  dryRun = false,
  position = "top-right",
  timeoutMs = 10000,
  env = process.env,
  nowMs = Date.now(),
} = {}) {
  const snapshot = await fetchQuotaSnapshot({
    execCommand,
    ccstatBin,
    provider,
    noCache,
    timeoutMs,
    env,
  });
  const notification = mapSnapshotToSummaryNotification(snapshot, { position, nowMs });
  if (dryRun) {
    return {
      ok: true,
      shown: 0,
      suppressed: 0,
      reason: "dry_run",
      dispatched: 0,
      notification,
      error: null,
    };
  }
  const notifyRes = await execCommand(herdrBin, notification.args, {
    timeoutMs: 5000,
    env,
  });
  const outcome = parseHerdrNotificationResult(notifyRes);
  return {
    ok: notifyRes.ok,
    shown: outcome.shown ? 1 : 0,
    suppressed: outcome.shown ? 0 : 1,
    reason: outcome.reason,
    dispatched: outcome.shown ? 1 : 0,
    notification,
    error: notifyRes.ok ? null : outcome.reason,
  };
}

function extractWorkspaceIdsFromSnapshot(rawJson) {
  let parsed;
  try {
    parsed = JSON.parse(rawJson);
  } catch {
    return [];
  }
  const root = parsed?.result && typeof parsed.result === "object" ? parsed.result : parsed;
  const list = Array.isArray(root?.workspaces)
    ? root.workspaces
    : Array.isArray(root?.spaces)
      ? root.spaces
      : [];
  return list
    .map((item) => item?.id || item?.workspace_id)
    .filter((id) => typeof id === "string" && id.trim().length > 0);
}

/** Sync `$quota` token onto Herdr workspace metadata (`herdr workspace report-metadata`). */
export async function runSyncSidebarFlow({
  execCommand = runBoundedCommand,
  readFile = defaultReadFile,
  ccstatBin = resolveCcstatBin(),
  herdrBin = resolveHerdrBin(),
  cachePath = null,
  workspaceId = null,
  ttlMs = 90000,
  noCache = false,
  dryRun = false,
  timeoutMs = 8000,
  env = process.env,
  nowMs = Date.now(),
} = {}) {
  const resolvedCache = cachePath || resolveQuotaCachePath(env);
  let snapshot = !noCache ? readCachedSnapshot(resolvedCache, { readFile }) : null;
  if (!snapshot || !evaluateSnapshotFreshness(snapshot, nowMs).fresh) {
    try {
      snapshot = await fetchQuotaSnapshot({
        execCommand,
        ccstatBin,
        noCache,
        timeoutMs,
        env,
      });
    } catch (err) {
      if (!snapshot) {
        return { ok: false, updated: 0, token: null, targets: [], error: err.message };
      }
    }
  }

  const tokenValue = formatSidebarQuotaToken(snapshot, { nowMs });

  let targets = [];
  if (workspaceId?.trim()) {
    targets = [workspaceId.trim()];
  } else if (env.HERDR_WORKSPACE_ID?.trim()) {
    targets = [env.HERDR_WORKSPACE_ID.trim()];
  } else if (env.HERDR_ACTIVE_WORKSPACE_ID?.trim()) {
    targets = [env.HERDR_ACTIVE_WORKSPACE_ID.trim()];
  } else {
    const snapRes = await execCommand(herdrBin, ["api", "snapshot", "--json"], {
      timeoutMs: 3000,
      env,
    });
    if (snapRes.ok) {
      targets = extractWorkspaceIdsFromSnapshot(snapRes.stdout);
    }
  }

  if (targets.length === 0) {
    return {
      ok: true,
      updated: 0,
      token: tokenValue,
      targets: [],
      error: null,
    };
  }

  const validTtl = Math.max(5000, Number(ttlMs) || 90000);
  if (dryRun) {
    return {
      ok: true,
      updated: 0,
      token: tokenValue,
      targets,
      argsList: targets.map((id) => [
        "workspace",
        "report-metadata",
        id,
        "--source",
        "plugin:ccstat.tokenmaxx",
        "--token",
        `quota=${tokenValue}`,
        "--ttl-ms",
        String(validTtl),
      ]),
      error: null,
    };
  }

  let updated = 0;
  const errors = [];
  for (const id of targets) {
    const res = await execCommand(
      herdrBin,
      [
        "workspace",
        "report-metadata",
        id,
        "--source",
        "plugin:ccstat.tokenmaxx",
        "--token",
        `quota=${tokenValue}`,
        "--ttl-ms",
        String(validTtl),
      ],
      { timeoutMs: 3000, env },
    );
    if (res.ok) {
      updated += 1;
    } else {
      errors.push(res.stderr.trim() || `exit ${res.code}`);
    }
  }

  return {
    ok: errors.length === 0,
    updated,
    token: tokenValue,
    targets,
    error: errors.length > 0 ? errors.join("; ") : null,
  };
}

/** Clipboard writers to try for this OS, in order. */
export function clipboardCommands(platform = process.platform) {
  if (platform === "darwin") return [["pbcopy", []]];
  if (platform === "win32") return [["clip", []]];
  return [
    ["wl-copy", []],
    ["xclip", ["-selection", "clipboard"]],
    ["xsel", ["--clipboard", "--input"]],
  ];
}

function writeToCommandStdin(bin, args, text, { env = process.env, timeoutMs = 5000 } = {}) {
  return new Promise((resolve) => {
    let settled = false;
    const done = (ok) => {
      if (!settled) {
        settled = true;
        resolve(ok);
      }
    };
    let child;
    try {
      child = spawn(bin, args, { env, stdio: ["pipe", "ignore", "ignore"] });
    } catch {
      done(false);
      return;
    }
    const timer = setTimeout(() => {
      child.kill();
      done(false);
    }, timeoutMs);
    child.on("error", () => {
      clearTimeout(timer);
      done(false);
    });
    child.on("close", (code) => {
      clearTimeout(timer);
      done(code === 0);
    });
    child.stdin.on("error", () => {});
    child.stdin.end(text);
  });
}

/** Copy text with the first clipboard tool that works. Resolves the tool name or null. */
export async function copyTextToClipboard(
  text,
  { platform = process.platform, env = process.env, write = writeToCommandStdin } = {},
) {
  for (const [bin, args] of clipboardCommands(platform)) {
    if (await write(bin, args, text, { env })) return bin;
  }
  return null;
}

/** Render the kickoff prompt (`ccstat quota prompt`), copy it, and confirm with a Herdr toast. */
export async function runCopyPromptFlow({
  execCommand = runBoundedCommand,
  copy = copyTextToClipboard,
  ccstatBin = resolveCcstatBin(),
  herdrBin = resolveHerdrBin(),
  position = "top-right",
  dryRun = false,
  timeoutMs = 10000,
  env = process.env,
} = {}) {
  const res = await execCommand(ccstatBin, ["quota", "prompt"], { timeoutMs, env });
  const prompt = (res.stdout || "").trim();
  if (!res.ok || !prompt) {
    return {
      ok: false,
      prompt: null,
      copiedWith: null,
      error:
        (res.stderr || "").trim() ||
        "ccstat quota prompt failed; update ccstat to a build with `quota prompt`.",
    };
  }
  if (dryRun) {
    return { ok: true, prompt, copiedWith: null, error: null };
  }
  const copiedWith = await copy(prompt, { env });
  const validPos = validatePosition(position);
  const firstTarget = prompt.split("\n").find((line) => line.startsWith("- ")) ?? "";
  const title = copiedWith ? "Tokenmaxx: kickoff prompt copied" : "Tokenmaxx: no clipboard tool found";
  const body = truncateText(
    sanitizeSingleLine(
      copiedWith
        ? firstTarget.replace(/^- /, "") || "Paste it into an agent to start."
        : "Install pbcopy, wl-copy, xclip or xsel, or run `ccstat quota prompt`.",
    ),
    MAX_HERDR_BODY_LEN,
  );
  await execCommand(
    herdrBin,
    ["notification", "show", title, "--body", body, "--position", validPos, "--sound", "none"],
    { timeoutMs: 5000, env },
  );
  return {
    ok: Boolean(copiedWith),
    prompt,
    copiedWith,
    error: copiedWith ? null : "no clipboard tool found",
  };
}

/** Open the shared kickoff prompt template in $VISUAL/$EDITOR (interactive; for a popup pane). */
export function runEditPromptFlow({
  ccstatBin = resolveCcstatBin(),
  env = process.env,
  spawnImpl = spawnSync,
} = {}) {
  const res = spawnImpl(ccstatBin, ["quota", "prompt", "edit"], { stdio: "inherit", env });
  if (res.error) {
    return { ok: false, error: `could not run ${ccstatBin}: ${res.error.message}` };
  }
  return res.status === 0
    ? { ok: true, error: null }
    : { ok: false, error: `ccstat quota prompt edit exited with ${res.status}` };
}
