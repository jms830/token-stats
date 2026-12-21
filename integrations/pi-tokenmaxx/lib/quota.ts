import { execFile } from "node:child_process";
import { existsSync as fsExistsSync } from "node:fs";
import { homedir as osHomedir } from "node:os";
import { delimiter as pathDelimiter, join as pathJoin } from "node:path";

export type QuotaProviderFilter =
  | "all"
  | "codex"
  | "antigravity"
  | "zai"
  | "cliproxy"
  | "claude";

export type PacingState =
  | "push_hard"
  | "upgrade_tier"
  | "on_pace"
  | "throttle"
  | "exhausted"
  | "blocked"
  | "stale"
  | "unknown";

export type SuggestedAction =
  | "push_flagship_fast"
  | "upgrade_tier"
  | "maintain"
  | "downgrade_tier"
  | "switch_provider";

export interface PacingMetrics {
  time_elapsed_pct: number | null;
  time_remaining_pct: number | null;
  surplus_pct: number | null;
  burn_multiplier_needed: number | null;
  state: PacingState;
  recommendation: string;
  suggested_action: SuggestedAction;
}

export interface QuotaBucket {
  id: string;
  provider: string;
  account: string;
  group?: string | null;
  window_label: string;
  window_minutes: number | null;
  used_pct: number;
  remaining_pct: number;
  resets_at?: string | null;
  resets_in_secs?: number | null;
  credits_balance?: number | null;
  plan_type?: string | null;
  source: string;
  fetched_at: string;
  pacing: PacingMetrics;
}

export interface TokenmaxxAlert {
  alert_id: string;
  bucket_id: string;
  provider: string;
  account: string;
  window_label: string;
  state: PacingState;
  suggested_action: SuggestedAction;
  headline: string;
  detail: string;
  remaining_pct: number;
  resets_at?: string | null;
  emitted_at: string;
}

export interface ProviderQuotaError {
  provider: string;
  message: string;
  retryable: boolean;
}

export interface QuotaSnapshot {
  schema_version: number;
  generated_at: string;
  stale_after_secs: number;
  from_cache: boolean;
  buckets: QuotaBucket[];
  alerts: TokenmaxxAlert[];
  provider_errors: ProviderQuotaError[];
}

export interface QuotaAlertsResponse {
  schema_version: number;
  generated_at: string;
  from_cache: boolean;
  alerts: TokenmaxxAlert[];
  provider_errors: ProviderQuotaError[];
}

export interface CommandResult {
  ok: boolean;
  code: number | string | null;
  stdout: string;
  stderr: string;
  missingBinary?: boolean;
  timedOut?: boolean;
}

export interface CommandOptions {
  timeoutMs?: number;
  signal?: AbortSignal;
  env?: Record<string, string | undefined>;
}

export type CommandRunner = (
  bin: string,
  args: readonly string[],
  options?: CommandOptions,
) => Promise<CommandResult>;

export interface PiCompletionItem {
  value: string;
  label: string;
  description?: string;
}

export interface PiExtensionUI {
  notify(message: string, level?: "info" | "warning" | "error"): void;
  setStatus?(key: string, text: string | undefined): void;
  /** Multi-line editor dialog; resolves undefined when cancelled. */
  editor?(title: string, prefill?: string): Promise<string | undefined>;
  /** Replace the text in Pi's input box. */
  setEditorText?(text: string): void;
  confirm?(title: string, message: string): Promise<boolean>;
}

export interface PiExtensionContext {
  ui: PiExtensionUI;
}

export interface PiToolTextContent {
  type: "text";
  text: string;
}

export interface PiToolResult<TDetails = Record<string, unknown>> {
  content: PiToolTextContent[];
  details: TDetails;
}

export interface PiToolDefinition {
  name: string;
  label: string;
  description: string;
  parameters: Record<string, unknown>;
  execute(
    id: string,
    params: Record<string, unknown>,
    signal?: AbortSignal,
    onUpdate?: unknown,
    ctx?: PiExtensionContext,
  ): Promise<PiToolResult>;
}

export interface PiCommandDefinition {
  description: string;
  getArgumentCompletions?: (prefix: string) => PiCompletionItem[];
  handler(args: string, ctx: PiExtensionContext): Promise<void> | void;
}

export interface PiExtensionAPI {
  registerCommand(name: string, def: PiCommandDefinition): void;
  registerTool(def: PiToolDefinition): void;
  on(
    event: string,
    handler: (event: unknown, ctx: PiExtensionContext) => Promise<void> | void,
  ): void;
}

export const CCSTAT_MISSING_HINT =
  "Install `ccstat` on PATH (`cargo install --path .` in token-stats) or set CCSTAT_BIN.";

/** Resolve `ccstat` binary path from `CCSTAT_BIN`, PATH, or OS Cargo/local bin fallbacks. */
export function resolveCcstatBin(
  env: Record<string, string | undefined> = process.env,
  opts: {
    existsSync?: (p: string) => boolean;
    platform?: string;
    homeDir?: string;
    delimiter?: string;
  } = {},
): string {
  const override = env.CCSTAT_BIN?.trim();
  if (override) {
    return override;
  }

  const checkExists = opts.existsSync ?? fsExistsSync;
  const platform = opts.platform ?? process.platform;
  const isWin = platform === "win32";
  const binName = isWin ? "ccstat.exe" : "ccstat";
  const sep = opts.delimiter ?? (isWin ? ";" : pathDelimiter);
  const rawPath = env.PATH ?? env.Path ?? "";

  for (const dir of rawPath.split(sep)) {
    const trimmed = dir.trim();
    if (!trimmed) {
      continue;
    }
    const candidate = pathJoin(trimmed, binName);
    try {
      if (checkExists(candidate)) {
        return candidate;
      }
    } catch {
      // ignore inaccessible PATH entries
    }
  }

  const home = (
    opts.homeDir ??
    env.HOME ??
    env.USERPROFILE ??
    osHomedir()
  ).trim();
  if (home) {
    const fallbacks = isWin
      ? [pathJoin(home, ".cargo", "bin", "ccstat.exe")]
      : [
          pathJoin(home, ".cargo", "bin", "ccstat"),
          pathJoin(home, ".local", "bin", "ccstat"),
        ];
    for (const candidate of fallbacks) {
      try {
        if (checkExists(candidate)) {
          return candidate;
        }
      } catch {
        // ignore missing candidate
      }
    }
  }

  return "ccstat";
}

/** Run `ccstat` with a bounded timeout, buffer cap, and optional AbortSignal. */
export function runBoundedCommand(
  bin: string,
  args: readonly string[],
  options: CommandOptions = {},
): Promise<CommandResult> {
  const timeoutMs = Math.max(100, options.timeoutMs ?? 8000);
  return new Promise((resolve) => {
    execFile(
      bin,
      args,
      {
        timeout: timeoutMs,
        maxBuffer: 2 * 1024 * 1024,
        env: options.env ?? process.env,
        encoding: "utf8",
        signal: options.signal,
      },
      (error, stdout, stderr) => {
        if (!error) {
          resolve({
            ok: true,
            code: 0,
            stdout: stdout ?? "",
            stderr: stderr ?? "",
          });
          return;
        }
        const errCode = error.code ?? null;
        const msg = error.message || String(error);
        const missingBinary =
          errCode === "ENOENT" ||
          /ENOENT|spawn .* ENOENT/i.test(msg);
        resolve({
          ok: false,
          code: errCode,
          stdout: error.stdout ?? stdout ?? "",
          stderr: error.stderr ?? stderr ?? msg,
          missingBinary,
          timedOut: Boolean(error.killed && error.signal === "SIGTERM"),
        });
      },
    );
  });
}

export interface ParsedQuotaArgs {
  provider: QuotaProviderFilter;
  noCache: boolean;
  alertsOnly: boolean;
  unknownTokens: string[];
}

export function normalizeProviderFilter(
  raw: string | undefined,
): QuotaProviderFilter | null {
  if (!raw) {
    return null;
  }
  switch (raw.trim().toLowerCase()) {
    case "all":
      return "all";
    case "codex":
      return "codex";
    case "antigravity":
    case "agy":
    case "gemini":
      return "antigravity";
    case "zai":
    case "z.ai":
    case "zhipu":
      return "zai";
    case "cliproxy":
    case "cliproxyapi":
    case "cpa":
      return "cliproxy";
    case "claude":
      return "claude";
    default:
      return null;
  }
}

/** Parse `/quota` command arguments into provider filter and boolean flags. */
export function parseQuotaCommandArgs(rawArgs: string): ParsedQuotaArgs {
  const tokens = rawArgs
    .trim()
    .split(/\s+/)
    .filter((t) => t.length > 0);

  let provider: QuotaProviderFilter = "all";
  let noCache = false;
  let alertsOnly = false;
  const unknownTokens: string[] = [];

  for (let i = 0; i < tokens.length; i += 1) {
    const token = tokens[i];
    if (token === "--fresh" || token === "--no-cache" || token === "-f") {
      noCache = true;
      continue;
    }
    if (token === "--alerts" || token === "--alerts-only" || token === "-a") {
      alertsOnly = true;
      continue;
    }
    if (token.startsWith("--provider=")) {
      const candidate = normalizeProviderFilter(token.slice("--provider=".length));
      if (candidate) {
        provider = candidate;
      } else {
        unknownTokens.push(token);
      }
      continue;
    }
    if (token === "--provider" && i + 1 < tokens.length) {
      const candidate = normalizeProviderFilter(tokens[i + 1]);
      if (candidate) {
        provider = candidate;
        i += 1;
      } else {
        unknownTokens.push(`${token} ${tokens[i + 1]}`);
        i += 1;
      }
      continue;
    }

    const asProvider = normalizeProviderFilter(token);
    if (asProvider) {
      provider = asProvider;
    } else {
      unknownTokens.push(token);
    }
  }

  return { provider, noCache, alertsOnly, unknownTokens };
}

export type FetchResult<T> =
  | { ok: true; data: T }
  | {
      ok: false;
      error: string;
      missingBinary: boolean;
      hint: string;
    };

/** Execute `ccstat quota --json` or `--alerts-only --json` and decode safely. */
export async function fetchQuotaJson<T = QuotaSnapshot>(
  runner: CommandRunner,
  opts: {
    ccstatBin?: string;
    provider?: QuotaProviderFilter;
    noCache?: boolean;
    alertsOnly?: boolean;
    timeoutMs?: number;
    signal?: AbortSignal;
    env?: Record<string, string | undefined>;
  } = {},
): Promise<FetchResult<T>> {
  const bin = opts.ccstatBin || resolveCcstatBin(opts.env);
  const args = ["quota"];
  if (opts.provider && opts.provider !== "all") {
    args.push("--provider", opts.provider);
  }
  if (opts.noCache) {
    args.push("--no-cache");
  }
  if (opts.alertsOnly) {
    args.push("--alerts-only");
  }
  args.push("--json");

  const res = await runner(bin, args, {
    timeoutMs: opts.timeoutMs ?? 10_000,
    signal: opts.signal,
    env: opts.env,
  });

  if (!res.ok) {
    const missingBinary = Boolean(res.missingBinary);
    const detail = missingBinary
      ? `ccstat binary "${bin}" not found.`
      : res.timedOut
        ? "ccstat quota command timed out."
        : res.stderr.trim() || `ccstat exited with code ${res.code ?? "unknown"}.`;
    return {
      ok: false,
      error: detail,
      missingBinary,
      hint: missingBinary
        ? CCSTAT_MISSING_HINT
        : "Run `ccstat quota --json` in a terminal to diagnose provider connectivity.",
    };
  }

  try {
    const parsed = JSON.parse(res.stdout) as T;
    return { ok: true, data: parsed };
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    return {
      ok: false,
      error: `Invalid JSON output from ccstat quota: ${msg}`,
      missingBinary: false,
      hint: "Verify your `ccstat` binary matches Quota & Tokenmaxx schema v1.",
    };
  }
}

/** Execute `ccstat quota --statusline` cleanly for Pi's footer/status readout. */
export async function fetchQuotaStatusline(
  runner: CommandRunner,
  opts: {
    ccstatBin?: string;
    provider?: QuotaProviderFilter;
    maxLen?: number;
    timeoutMs?: number;
    signal?: AbortSignal;
    env?: Record<string, string | undefined>;
  } = {},
): Promise<{ ok: boolean; text: string; missingBinary: boolean }> {
  const bin = opts.ccstatBin || resolveCcstatBin(opts.env);
  const args = ["quota", "--statusline"];
  if (opts.provider && opts.provider !== "all") {
    args.push("--provider", opts.provider);
  }

  const res = await runner(bin, args, {
    timeoutMs: opts.timeoutMs ?? 3500,
    signal: opts.signal,
    env: opts.env,
  });

  if (!res.ok) {
    return {
      ok: false,
      text: "quota: unavailable",
      missingBinary: Boolean(res.missingBinary),
    };
  }

  const clean = stripAnsi(res.stdout).replace(/\s+/g, " ").trim();
  const maxLen = Math.max(20, opts.maxLen ?? 88);
  const text = clean ? truncateText(clean, maxLen) : "quota: none";
  return { ok: true, text, missingBinary: false };
}

export function stripAnsi(input: string): string {
  return String(input ?? "").replace(
    /[\u001b\u009b][[()#;?]*(?:[0-9]{1,4}(?:;[0-9]{0,4})*)?[0-9A-ORZcf-nqry=><~]/g,
    "",
  );
}

export function truncateText(text: string, maxLen: number): string {
  const chars = Array.from(text);
  if (chars.length <= maxLen) {
    return text;
  }
  return maxLen <= 1
    ? chars.slice(0, Math.max(0, maxLen)).join("")
    : `${chars.slice(0, maxLen - 1).join("")}…`;
}

export function stateShortTag(state: PacingState): string {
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

export function actionLabel(action: SuggestedAction): string {
  switch (action) {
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
  }
}

export function formatResetCountdown(
  resetsInSecs: number | null | undefined,
  resetsAt: string | null | undefined,
  nowMs: number = Date.now(),
): string {
  let secs: number | null =
    typeof resetsInSecs === "number" && Number.isFinite(resetsInSecs)
      ? Math.trunc(resetsInSecs)
      : null;

  if (secs === null && resetsAt) {
    const parsed = Date.parse(resetsAt);
    if (Number.isFinite(parsed)) {
      secs = Math.trunc((parsed - nowMs) / 1000);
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

function formatProviderName(bucket: QuotaBucket): string {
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

function progressBar(remainingPct: number): string {
  const clamped = Math.max(0, Math.min(100, remainingPct));
  const filled = Math.round((clamped / 100) * 10);
  return `[${"█".repeat(filled)}${"░".repeat(10 - filled)}]`;
}

/** Format full `QuotaSnapshot` into human-readable Pi notification/chat output. */
export function formatQuotaReport(snapshot: QuotaSnapshot): string {
  const sourceTag = snapshot.from_cache ? "cached" : "live";
  const topInsight =
    snapshot.alerts[0]?.detail ||
    (snapshot.buckets.length === 0
      ? "No active quota buckets discovered."
      : "All active quota windows are on pace.");

  const lines: string[] = [
    `Tokenmaxx Quota · ${snapshot.buckets.length} bucket(s) · ${sourceTag} · ${snapshot.alerts.length} alert(s)`,
    `Insight: ${topInsight}`,
  ];

  if (snapshot.buckets.length > 0) {
    lines.push("");
    for (const b of snapshot.buckets) {
      const prov = formatProviderName(b);
      const win = b.plan_type ? `${b.window_label} (${b.plan_type})` : b.window_label;
      const pct = Math.round(Math.max(0, Math.min(100, b.remaining_pct)));
      const reset = formatResetCountdown(b.resets_in_secs, b.resets_at);
      const tag = stateShortTag(b.pacing.state);
      lines.push(
        `• ${prov} · ${win}: ${progressBar(pct)} ${pct}% left (reset: ${reset}) [${tag}]`,
      );
    }
  }

  if (snapshot.alerts.length > 0) {
    lines.push("");
    lines.push("Recommendations:");
    for (const alert of snapshot.alerts) {
      lines.push(
        `  -> [${stateShortTag(alert.state)}] ${actionLabel(alert.suggested_action)}: ${alert.detail}`,
      );
    }
  }

  const creditsSeen = new Set<string>();
  for (const b of snapshot.buckets) {
    if (typeof b.credits_balance === "number" && Number.isFinite(b.credits_balance)) {
      const line = `Credits: ${formatProviderName(b)} (${b.plan_type || "plan"}) · ${b.credits_balance.toFixed(2)} remaining`;
      if (!creditsSeen.has(line)) {
        if (creditsSeen.size === 0) {
          lines.push("");
        }
        creditsSeen.add(line);
        lines.push(line);
      }
    }
  }

  if (snapshot.provider_errors.length > 0) {
    lines.push("");
    lines.push("Warnings:");
    for (const err of snapshot.provider_errors) {
      lines.push(`  ! ${err.provider}: ${err.message}`);
    }
  }

  return lines.join("\n");
}

/** Format `ccstat quota --alerts-only --json` response. */
export function formatAlertsReport(payload: QuotaAlertsResponse): string {
  if (payload.alerts.length === 0 && payload.provider_errors.length === 0) {
    return "No active tokenmaxx quota alerts.";
  }
  const lines: string[] = [];
  if (payload.alerts.length === 0) {
    lines.push("No active tokenmaxx quota alerts.");
  } else {
    lines.push(`Tokenmaxx Alerts (${payload.alerts.length}):`);
    for (const alert of payload.alerts) {
      lines.push(
        `• [${stateShortTag(alert.state)}] ${actionLabel(alert.suggested_action)} — ${alert.detail}`,
      );
    }
  }
  if (payload.provider_errors.length > 0) {
    lines.push("Warnings:");
    for (const err of payload.provider_errors) {
      lines.push(`  ! ${err.provider}: ${err.message}`);
    }
  }
  return lines.join("\n");
}

/** Build structured Pi agent tool result without throwing on CLI/missing-binary failures. */
export function buildToolResponse(
  result: FetchResult<QuotaSnapshot | QuotaAlertsResponse>,
  alertsOnly: boolean,
): PiToolResult {
  if (!result.ok) {
    return {
      content: [
        {
          type: "text",
          text: `Quota status unavailable: ${result.error} ${result.hint}`,
        },
      ],
      details: {
        ok: false,
        error: result.error,
        missing_binary: result.missingBinary,
        hint: result.hint,
      },
    };
  }

  if (alertsOnly) {
    const payload = result.data as QuotaAlertsResponse;
    const topAlert = payload.alerts[0] ?? null;
    return {
      content: [{ type: "text", text: formatAlertsReport(payload) }],
      details: {
        ok: true,
        alerts_only: true,
        schema_version: payload.schema_version,
        from_cache: payload.from_cache,
        alert_count: payload.alerts.length,
        recommended_action: topAlert?.suggested_action ?? "maintain",
        top_recommendation: topAlert?.detail ?? null,
        alerts: payload.alerts,
        provider_errors: payload.provider_errors,
      },
    };
  }

  const snapshot = result.data as QuotaSnapshot;
  const topAlert = snapshot.alerts[0] ?? null;
  const urgentBucket =
    snapshot.buckets.find((b) =>
      ["push_hard", "exhausted", "throttle", "upgrade_tier"].includes(b.pacing.state),
    ) ?? null;
  const recommendedAction: SuggestedAction =
    topAlert?.suggested_action ?? urgentBucket?.pacing.suggested_action ?? "maintain";
  const topRecommendation =
    topAlert?.detail ?? urgentBucket?.pacing.recommendation ?? null;

  return {
    content: [{ type: "text", text: formatQuotaReport(snapshot) }],
    details: {
      ok: true,
      alerts_only: false,
      schema_version: snapshot.schema_version,
      from_cache: snapshot.from_cache,
      bucket_count: snapshot.buckets.length,
      alert_count: snapshot.alerts.length,
      recommended_action: recommendedAction,
      top_recommendation: topRecommendation,
      snapshot,
    },
  };
}

/** Template in effect for the tokenmaxx kickoff prompt (`ccstat --json quota prompt show`). */
export interface PromptTemplateInfo {
  template_path: string;
  custom: boolean;
  template: string;
  default_template: string;
}

export type PromptAction = "render" | "edit" | "reset" | "path";

/** Parse `/quota prompt [edit|reset|path]`; null when the args aren't a prompt command. */
export function parsePromptCommandArgs(rawArgs: string): PromptAction | null | "invalid" {
  const tokens = String(rawArgs ?? "")
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
  if (tokens[0] !== "prompt") return null;
  if (tokens.length === 1) return "render";
  if (tokens.length === 2 && ["edit", "reset", "path"].includes(tokens[1]!)) {
    return tokens[1] as PromptAction;
  }
  return "invalid";
}

async function runCcstatText(
  runner: CommandRunner,
  args: string[],
  opts: {
    ccstatBin?: string;
    timeoutMs?: number;
    env?: Record<string, string | undefined>;
  },
): Promise<FetchResult<string>> {
  const bin = opts.ccstatBin || resolveCcstatBin(opts.env);
  const res = await runner(bin, args, {
    timeoutMs: opts.timeoutMs ?? 10_000,
    env: opts.env,
  });
  if (res.ok) return { ok: true, data: res.stdout };
  const missingBinary = Boolean(res.missingBinary);
  return {
    ok: false,
    error: missingBinary
      ? `ccstat binary "${bin}" not found.`
      : res.timedOut
        ? `ccstat ${args.join(" ")} timed out.`
        : res.stderr.trim() || `ccstat exited with code ${res.code ?? "unknown"}.`,
    missingBinary,
    hint: missingBinary
      ? CCSTAT_MISSING_HINT
      : "Update ccstat (the `quota prompt` command needs ccstat 0.6.2 from token-stats master or newer).",
  };
}

/** Render the kickoff prompt from live quota and the user's template. */
export async function fetchKickoffPrompt(
  runner: CommandRunner,
  opts: { ccstatBin?: string; timeoutMs?: number; env?: Record<string, string | undefined> } = {},
): Promise<FetchResult<string>> {
  const res = await runCcstatText(runner, ["quota", "prompt"], opts);
  return res.ok ? { ok: true, data: res.data.trim() } : res;
}

/** Read the template in effect, its path, and the default. */
export async function fetchPromptTemplate(
  runner: CommandRunner,
  opts: { ccstatBin?: string; timeoutMs?: number; env?: Record<string, string | undefined> } = {},
): Promise<FetchResult<PromptTemplateInfo>> {
  const res = await runCcstatText(runner, ["--json", "quota", "prompt", "show"], opts);
  if (!res.ok) return res;
  try {
    const info = JSON.parse(res.data) as PromptTemplateInfo;
    if (typeof info?.template !== "string" || typeof info?.template_path !== "string") {
      throw new Error("missing template fields");
    }
    return { ok: true, data: info };
  } catch (err) {
    return {
      ok: false,
      error: `Invalid JSON from ccstat quota prompt show: ${err instanceof Error ? err.message : String(err)}`,
      missingBinary: false,
      hint: "Update ccstat to a build with `ccstat quota prompt`.",
    };
  }
}

/** Save a new template (`--text=` so text starting with `-` isn't read as a flag). */
export async function savePromptTemplate(
  runner: CommandRunner,
  text: string,
  opts: { ccstatBin?: string; timeoutMs?: number; env?: Record<string, string | undefined> } = {},
): Promise<FetchResult<string>> {
  return runCcstatText(runner, ["quota", "prompt", "set", `--text=${text}`], opts);
}

/** Delete the custom template so the default applies again. */
export async function resetPromptTemplate(
  runner: CommandRunner,
  opts: { ccstatBin?: string; timeoutMs?: number; env?: Record<string, string | undefined> } = {},
): Promise<FetchResult<string>> {
  return runCcstatText(runner, ["quota", "prompt", "reset"], opts);
}
