import { execFile } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

export const MAX_T3_PROMPT_LEN = 8000;
export const DEFAULT_T3_COOLDOWN_SECS = 1800;

export function resolveCcstatBin(env = process.env) {
  return env.CCSTAT_BIN?.trim() || "ccstat";
}

export function resolveT3AlertStatePath(env = process.env, explicitPath = null) {
  if (explicitPath?.trim()) {
    return explicitPath.trim();
  }
  if (env.T3_TOKENMAXX_STATE_PATH?.trim()) {
    return env.T3_TOKENMAXX_STATE_PATH.trim();
  }
  const cacheBase = env.XDG_CACHE_HOME?.trim() || path.join(os.homedir(), ".cache");
  return path.join(cacheBase, "ccstat", "t3-tokenmaxx-alerts.json");
}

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

export function mapProviderToT3Driver(provider) {
  switch (String(provider || "").trim().toLowerCase()) {
    case "codex":
      return "codex";
    case "antigravity":
    case "agy":
      return "antigravity";
    case "claude":
    case "cliproxy":
      return "claude";
    default:
      return null;
  }
}

/** Build a verified T3 Code `t3code://new` deep link capped strictly at 8000 chars. */
export function buildT3DeepLink({
  prompt,
  provider = null,
  model = null,
  repo = null,
  scheme = "t3code",
} = {}) {
  const validScheme = scheme === "t3code-dev" ? "t3code-dev" : "t3code";
  const url = new URL(`${validScheme}://new`);
  const cleanPrompt = Array.from(String(prompt || "Check quota headroom via ccstat_quota."))
    .slice(0, MAX_T3_PROMPT_LEN)
    .join("");
  url.searchParams.set("prompt", cleanPrompt);

  if (provider?.trim()) {
    url.searchParams.set("provider", provider.trim().toLowerCase());
  }
  if (model?.trim()) {
    url.searchParams.set("model", model.trim());
  }
  if (repo?.trim()) {
    url.searchParams.set("repo", repo.trim());
  }
  return url.toString();
}

/** Validate T3 Code scheduled-task webhook URL (`/api/hooks/<taskId>/<token>` or `/v1/hooks/<tunnel>/<taskId>/<token>`). */
export function validateT3WebhookUrl(rawUrl) {
  const parsed = new URL(String(rawUrl || "").trim());
  if (!["http:", "https:"].includes(parsed.protocol)) {
    throw new Error(`Unsupported webhook protocol: ${parsed.protocol}`);
  }
  const p = parsed.pathname;
  const isLocalHook = /^\/api\/hooks\/[^/]+\/[^/]+\/?$/.test(p);
  const isRelayHook = /^\/v1\/hooks\/[^/]+\/[^/]+\/[^/]+\/?$/.test(p);
  if (!isLocalHook && !isRelayHook) {
    throw new Error(
      `Invalid T3 Code webhook path "${p}". Expected /api/hooks/<taskId>/<token> or /v1/hooks/<tunnel>/<taskId>/<token>.`,
    );
  }
  return parsed.toString();
}

/** Sign webhook JSON payload with HMAC-SHA256 (`sha256=<hex>`). */
export function signWebhookPayload(rawBody, secret) {
  const digest = crypto
    .createHmac("sha256", String(secret))
    .update(String(rawBody))
    .digest("hex");
  return `sha256=${digest}`;
}

function buildKickoffDraftPrompt(sortedAlerts) {
  const lines = sortedAlerts.slice(0, 4).map((a) => {
    const raw = a?.remaining_pct;
    const n = raw === null || raw === undefined || raw === "" ? Number.NaN : Number(raw);
    // Unknown percentages read as n/a, never as 0% left.
    const pct = Number.isFinite(n) ? `${Math.round(Math.max(0, Math.min(100, n)))}%` : "n/a";
    return `- ${a.provider} (${a.account}/${a.window_label}): ${pct} left [${a.state}] — ${a.detail || a.headline}`;
  });
  return [
    "Tokenmaxx alert triggered — prioritize high-value work on surplus quota in flagship/fast mode before reset:",
    ...lines,
    "Call `ccstat_quota` and `ccstat_usage_summary` to confirm live capacity before dispatching.",
  ].join("\n");
}

/** Build structured webhook payload compatible with T3 Code webhook filters and dedupe. */
export function buildT3WebhookPayload(
  alerts,
  {
    generatedAt = new Date().toISOString(),
    source = "ccstat",
    scheme = "t3code",
    repo = null,
    provider = null,
    model = null,
  } = {},
) {
  const sorted = (Array.isArray(alerts) ? alerts : [])
    .slice()
    .sort((a, b) => stateUrgencyRank(b?.state) - stateUrgencyRank(a?.state));

  if (sorted.length === 0) {
    throw new Error("buildT3WebhookPayload requires at least one alert.");
  }

  const top = sorted[0];
  const mappedProvider = provider || mapProviderToT3Driver(top.provider);
  const draftPrompt = buildKickoffDraftPrompt(sorted);
  const deepLink = buildT3DeepLink({
    prompt: draftPrompt,
    provider: mappedProvider,
    model,
    repo,
    scheme,
  });

  return {
    event: "ccstat.quota.alerts",
    schema_version: 1,
    source,
    generated_at: generatedAt,
    alert_id: top.alert_id,
    alert_count: sorted.length,
    state: top.state,
    suggested_action: top.suggested_action,
    headline: top.headline,
    detail: top.detail,
    deep_link: deepLink,
    alerts: sorted,
  };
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

export function loadT3AlertState(statePath, { readFile = defaultReadFile } = {}) {
  const empty = { schema_version: 1, buckets: {} };
  if (!statePath) return empty;
  try {
    const raw = readFile(statePath);
    if (!raw) return empty;
    const parsed = JSON.parse(raw);
    if (!parsed || typeof parsed !== "object" || typeof parsed.buckets !== "object") {
      return empty;
    }
    return { schema_version: 1, buckets: { ...parsed.buckets } };
  } catch {
    return empty;
  }
}

export function shouldTriggerT3Alert(
  alert,
  prevRecord,
  { cooldownSecs = DEFAULT_T3_COOLDOWN_SECS, noCooldown = false, nowMs = Date.now() } = {},
) {
  if (noCooldown || !prevRecord) return true;
  if (stateUrgencyRank(alert?.state) > stateUrgencyRank(prevRecord.state)) return true;

  const prevResetMs = prevRecord.resets_at ? Date.parse(prevRecord.resets_at) : Number.NaN;
  const nextResetMs = alert?.resets_at ? Date.parse(alert.resets_at) : Number.NaN;
  if (
    Number.isFinite(nextResetMs) &&
    (!Number.isFinite(prevResetMs) || Math.abs(nextResetMs - prevResetMs) > 60_000)
  ) {
    return true;
  }

  const prevAtMs = prevRecord.alerted_at ? Date.parse(prevRecord.alerted_at) : Number.NaN;
  if (!Number.isFinite(prevAtMs)) return true;
  return (nowMs - prevAtMs) / 1000 >= Math.max(1, Number(cooldownSecs) || DEFAULT_T3_COOLDOWN_SECS);
}

async function defaultExecCommand(bin, args, { timeoutMs = 10_000, env = process.env } = {}) {
  try {
    const { stdout, stderr } = await execFileAsync(bin, args, {
      timeout: timeoutMs,
      maxBuffer: 2 * 1024 * 1024,
      env,
      encoding: "utf8",
    });
    return { ok: true, code: 0, stdout: stdout ?? "", stderr: stderr ?? "" };
  } catch (err) {
    return {
      ok: false,
      code: typeof err.code === "number" ? err.code : 1,
      stdout: typeof err.stdout === "string" ? err.stdout : "",
      stderr: typeof err.stderr === "string" ? err.stderr : err.message || String(err),
    };
  }
}

function escapeAppleScriptString(text) {
  return String(text ?? "")
    .replace(/\\/g, "\\\\")
    .replace(/"/g, '\\"');
}

export async function sendMacOsT3AlertNotification(
  payload,
  { execCommand = defaultExecCommand, platform = process.platform, env = process.env } = {},
) {
  if (platform !== "darwin") {
    return { ok: false, method: "unsupported_platform" };
  }
  const tn = await execCommand(
    "terminal-notifier",
    [
      "-title",
      payload.headline,
      "-message",
      payload.detail,
      "-open",
      payload.deep_link,
      "-group",
      "ccstat.t3code.tokenmaxx",
    ],
    { timeoutMs: 4000, env },
  );
  if (tn.ok) {
    return { ok: true, method: "terminal-notifier" };
  }
  const script = `display notification "${escapeAppleScriptString(payload.detail)}" with title "${escapeAppleScriptString(payload.headline)}"`;
  const osa = await execCommand("osascript", ["-e", script], { timeoutMs: 4000, env });
  return { ok: osa.ok, method: "osascript", error: osa.ok ? null : osa.stderr };
}

/**
 * Evaluate candidate quota alerts via `ccstat quota --alerts-only --json --no-cooldown --no-webhook`
 * and deliver a signed T3 Code webhook + optional macOS click-to-open `t3code://new` notification.
 */
export async function runT3AlertFlow({
  execCommand = defaultExecCommand,
  readFile = defaultReadFile,
  writeFile = defaultWriteFileAtomic,
  fetchImpl = globalThis.fetch,
  ccstatBin = resolveCcstatBin(),
  webhookUrl = null,
  webhookSecret = null,
  signatureHeader = "X-Tokenmaxx-Signature",
  provider = null,
  targetProvider = null,
  targetModel = null,
  repo = null,
  scheme = "t3code",
  noCache = false,
  noCooldown = false,
  cooldownSecs = DEFAULT_T3_COOLDOWN_SECS,
  statePath = null,
  dryRun = false,
  notifyOs = false,
  timeoutMs = 10_000,
  env = process.env,
  platform = process.platform,
  nowMs = Date.now(),
} = {}) {
  const resolvedStatePath = resolveT3AlertStatePath(env, statePath);
  const resolvedWebhook = webhookUrl?.trim() || env.T3_TOKENMAXX_WEBHOOK_URL?.trim() || null;
  const resolvedSecret = webhookSecret?.trim() || env.T3_TOKENMAXX_WEBHOOK_SECRET?.trim() || null;

  if (resolvedWebhook) {
    validateT3WebhookUrl(resolvedWebhook);
  }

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
      delivered: false,
      webhookStatus: null,
      payload: null,
      alertsEvaluated: [],
      alertsTriggered: [],
      error: `ccstat failed (exit ${res.code}): ${res.stderr.trim() || "unknown error"}`,
    };
  }

  let parsed;
  try {
    parsed = JSON.parse(res.stdout);
  } catch (err) {
    return {
      ok: false,
      delivered: false,
      webhookStatus: null,
      payload: null,
      alertsEvaluated: [],
      alertsTriggered: [],
      error: `Invalid JSON from ccstat: ${err.message}`,
    };
  }

  const candidateAlerts = Array.isArray(parsed?.alerts) ? parsed.alerts : [];
  const state = loadT3AlertState(resolvedStatePath, { readFile });
  const dueAlerts = candidateAlerts.filter((a) => {
    const key = a?.bucket_id || a?.alert_id;
    return shouldTriggerT3Alert(a, state.buckets[key], {
      cooldownSecs,
      noCooldown,
      nowMs,
    });
  });

  if (dueAlerts.length === 0) {
    return {
      ok: true,
      delivered: false,
      webhookStatus: null,
      payload: null,
      alertsEvaluated: candidateAlerts,
      alertsTriggered: [],
      error: null,
    };
  }

  const payload = buildT3WebhookPayload(dueAlerts, {
    generatedAt: parsed?.generated_at || new Date(nowMs).toISOString(),
    scheme,
    repo,
    provider: targetProvider,
    model: targetModel,
  });

  if (dryRun) {
    return {
      ok: true,
      delivered: false,
      webhookStatus: null,
      payload,
      alertsEvaluated: candidateAlerts,
      alertsTriggered: dueAlerts,
      error: null,
    };
  }

  let webhookDelivered = false;
  let webhookStatus = null;
  let webhookError = null;

  if (resolvedWebhook) {
    const bodyText = JSON.stringify(payload);
    const headers = {
      "Content-Type": "application/json",
      "User-Agent": "ccstat-t3code-tokenmaxx/1",
    };
    if (resolvedSecret) {
      headers[signatureHeader] = signWebhookPayload(bodyText, resolvedSecret);
    }

    try {
      const resp = await fetchImpl(resolvedWebhook, {
        method: "POST",
        headers,
        body: bodyText,
        signal: AbortSignal.timeout(timeoutMs),
      });
      webhookStatus = resp.status;
      if (resp.ok) {
        webhookDelivered = true;
      } else {
        webhookError = `Webhook returned HTTP ${resp.status}`;
      }
    } catch (err) {
      webhookError = err?.message ? String(err.message) : String(err);
    }
  }

  let osNotified = false;
  if (notifyOs) {
    const osRes = await sendMacOsT3AlertNotification(payload, { execCommand, platform, env });
    osNotified = Boolean(osRes.ok);
  }

  const delivered = resolvedWebhook ? webhookDelivered : osNotified;
  if (delivered) {
    const emittedIso = new Date(nowMs).toISOString();
    for (const alert of dueAlerts) {
      const key = alert?.bucket_id || alert?.alert_id;
      if (key) {
        state.buckets[key] = {
          state: alert.state,
          resets_at: alert.resets_at ?? null,
          alerted_at: emittedIso,
        };
      }
    }
    writeFile(resolvedStatePath, `${JSON.stringify(state, null, 2)}\n`);
  }

  return {
    ok: webhookError === null,
    delivered,
    webhookStatus,
    osNotified,
    payload,
    alertsEvaluated: candidateAlerts,
    alertsTriggered: dueAlerts,
    error: webhookError,
  };
}
