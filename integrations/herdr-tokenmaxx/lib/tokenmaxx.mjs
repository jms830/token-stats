import { execFile } from "node:child_process";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

export const VALID_POSITIONS = new Set([
  "top-left",
  "top-right",
  "bottom-left",
  "bottom-right",
]);

export const VALID_SOUNDS = new Set(["auto", "none", "done", "request"]);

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
  const chars = Array.from(String(text ?? ""));
  if (chars.length <= maxLen) {
    return chars.join("");
  }
  if (maxLen <= 1) {
    return chars.slice(0, Math.max(0, maxLen)).join("");
  }
  return `${chars.slice(0, maxLen - 1).join("")}…`;
}

/** Sanitize and bound single-line output for Herdr `tab_bar_right`. */
export function formatStatusline(rawOutput, maxLen = 96) {
  const clean = stripAnsi(rawOutput).replace(/\s+/g, " ").trim();
  if (!clean) {
    return "quota: unavailable";
  }
  return truncateText(clean, Math.max(16, Number(maxLen) || 96));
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
    case "stale":
      return "STALE";
    default:
      return "?";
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

/** Format display countdown from precomputed `resets_in_secs` or ISO timestamp. */
export function formatResetCountdown(resetsInSecs, resetsAt = null, nowMs = Date.now()) {
  let secs =
    typeof resetsInSecs === "number" && Number.isFinite(resetsInSecs)
      ? Math.trunc(resetsInSecs)
      : null;

  if (secs === null && resetsAt) {
    const targetMs = Date.parse(resetsAt);
    if (Number.isFinite(targetMs)) {
      secs = Math.trunc((targetMs - nowMs) / 1000);
    }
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

function formatProviderDisplay(bucket) {
  const base =
    !bucket.account ||
    bucket.account === "default" ||
    bucket.account === bucket.provider
      ? bucket.provider
      : `${bucket.provider}:${bucket.account}`;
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
  { width = 98, statusMessage = "" } = {},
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
      const pct = Math.round(Math.max(0, Math.min(100, Number(b.remaining_pct) || 0)));
      const bar = `${renderProgressBar(pct, 10)} ${padLeft(`${pct}%`, 4)}`;
      const reset = formatResetCountdown(b.resets_in_secs, b.resets_at ?? null);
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
          .filter((b) => b.pacing && ["push_hard", "upgrade_tier", "throttle", "exhausted"].includes(b.pacing.state))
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

/** Convert a `TokenmaxxAlert` into structured `herdr notification show` parameters. */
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
  const pct = Math.round(Number(alert?.remaining_pct) || 0);
  const title = `Tokenmaxx ${tag}: ${alert?.provider || "quota"}${accountSuffix} ${alert?.window_label || ""} (${pct}% left)`.replace(
    /\s+/g,
    " ",
  );

  const action = actionLabel(alert?.suggested_action);
  const reset = formatResetCountdown(null, alert?.resets_at ?? null, nowMs);
  const resetClause = reset !== "-" ? ` (resets in ${reset})` : "";
  const detail = String(alert?.detail || alert?.headline || "").replace(/\s+/g, " ").trim();
  const body = detail
    ? `Action: ${action}${resetClause} — ${detail}`
    : `Action: ${action}${resetClause}`;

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

/** Summarize top quota status as a quiet toast payload for manual trigger. */
export function mapSnapshotToSummaryNotification(
  snapshot,
  { position = "top-right" } = {},
) {
  const validPos = validatePosition(position);
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const alerts = Array.isArray(snapshot?.alerts) ? snapshot.alerts : [];

  if (buckets.length === 0) {
    const title = "Tokenmaxx: no active quota buckets";
    const body = "Run `ccstat quota` to verify configured providers.";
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

  const title =
    alerts.length > 0
      ? `Tokenmaxx: ${alerts.length} alert(s) across ${buckets.length} windows`
      : `Tokenmaxx: ${buckets.length} quota windows on pace`;

  const topLines = buckets
    .slice(0, 4)
    .map((b) => {
      const pct = Math.round(Number(b.remaining_pct) || 0);
      const reset = formatResetCountdown(b.resets_in_secs, b.resets_at ?? null);
      return `${formatProviderDisplay(b)} ${b.window_label}: ${pct}% left (${reset}) [${stateShortTag(b.pacing?.state)}]`;
    })
    .join(" | ");

  const body =
    alerts[0]?.detail ? `${alerts[0].detail}\n${topLines}` : topLines;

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

/** Fetch compact statusline text from `ccstat quota --statusline`. */
export async function runStatuslineFlow({
  execCommand = runBoundedCommand,
  ccstatBin = resolveCcstatBin(),
  provider = null,
  maxLen = 96,
  timeoutMs = 5000,
  env = process.env,
} = {}) {
  const args = ["quota", "--statusline"];
  if (provider && provider !== "all") {
    args.push("--provider", provider);
  }
  const res = await execCommand(ccstatBin, args, { timeoutMs, env });
  if (!res.ok) {
    return "quota: unavailable";
  }
  return formatStatusline(res.stdout, maxLen);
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

/** Poll `ccstat quota --alerts-only --json` and dispatch Herdr notifications for active alerts. */
export async function runNotifyFlow({
  execCommand = runBoundedCommand,
  ccstatBin = resolveCcstatBin(),
  herdrBin = resolveHerdrBin(),
  provider = null,
  noCache = false,
  noCooldown = false,
  dryRun = false,
  position = "top-right",
  sound = "auto",
  timeoutMs = 10000,
  env = process.env,
  nowMs = Date.now(),
} = {}) {
  const validPosition = validatePosition(position);
  const validSound = validateSound(sound);

  const args = ["quota", "--alerts-only", "--json"];
  if (provider && provider !== "all") {
    args.push("--provider", provider);
  }
  if (noCache) {
    args.push("--no-cache");
  }
  if (noCooldown) {
    args.push("--no-cooldown");
  }

  const res = await execCommand(ccstatBin, args, { timeoutMs, env });
  if (!res.ok) {
    return {
      ok: false,
      dispatched: 0,
      notifications: [],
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
      dispatched: 0,
      notifications: [],
      providerErrors: [],
      error: `Invalid JSON from ccstat: ${err.message}`,
    };
  }

  const alerts = Array.isArray(parsed?.alerts) ? parsed.alerts : [];
  const providerErrors = Array.isArray(parsed?.provider_errors)
    ? parsed.provider_errors
    : [];

  if (alerts.length === 0) {
    return {
      ok: true,
      dispatched: 0,
      notifications: [],
      providerErrors,
      error: null,
    };
  }

  const notifications = alerts.map((alert) =>
    mapAlertToNotification(alert, {
      position: validPosition,
      sound: validSound,
      nowMs,
    }),
  );

  if (dryRun) {
    return {
      ok: true,
      dispatched: 0,
      notifications,
      providerErrors,
      error: null,
    };
  }

  let dispatched = 0;
  const dispatchErrors = [];
  for (const note of notifications) {
    const notifyRes = await execCommand(herdrBin, note.args, {
      timeoutMs: 5000,
      env,
    });
    if (notifyRes.ok) {
      dispatched += 1;
    } else {
      dispatchErrors.push(
        notifyRes.stderr.trim() || `herdr notification exit ${notifyRes.code}`,
      );
    }
  }

  return {
    ok: dispatchErrors.length === 0,
    dispatched,
    notifications,
    providerErrors,
    error: dispatchErrors.length > 0 ? dispatchErrors.join("; ") : null,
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
} = {}) {
  const snapshot = await fetchQuotaSnapshot({
    execCommand,
    ccstatBin,
    provider,
    noCache,
    timeoutMs,
    env,
  });
  const notification = mapSnapshotToSummaryNotification(snapshot, { position });
  if (dryRun) {
    return { ok: true, dispatched: 0, notification, error: null };
  }
  const notifyRes = await execCommand(herdrBin, notification.args, {
    timeoutMs: 5000,
    env,
  });
  return {
    ok: notifyRes.ok,
    dispatched: notifyRes.ok ? 1 : 0,
    notification,
    error: notifyRes.ok
      ? null
      : notifyRes.stderr.trim() || `herdr notification exit ${notifyRes.code}`,
  };
}
