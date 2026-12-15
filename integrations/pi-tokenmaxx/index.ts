import {
  buildToolResponse,
  type CommandRunner,
  fetchKickoffPrompt,
  fetchPromptTemplate,
  fetchQuotaJson,
  fetchQuotaStatusline,
  formatAlertsReport,
  formatQuotaReport,
  normalizeProviderFilter,
  parsePromptCommandArgs,
  parseQuotaCommandArgs,
  type PiExtensionAPI,
  type PiExtensionContext,
  type QuotaAlertsResponse,
  type QuotaProviderFilter,
  type QuotaSnapshot,
  resetPromptTemplate,
  resolveCcstatBin,
  runBoundedCommand,
  savePromptTemplate,
} from "./lib/quota.ts";

export const STATUS_KEY = "tokenmaxx-quota";

const COMPLETION_OPTIONS = [
  { value: "all", label: "all", description: "All configured quota providers" },
  { value: "codex", label: "codex", description: "Codex local rate limits" },
  {
    value: "antigravity",
    label: "antigravity",
    description: "Antigravity Gemini & 3P buckets",
  },
  { value: "zai", label: "zai", description: "Z.ai Coding Plan limits" },
  {
    value: "cliproxy",
    label: "cliproxy",
    description: "CLIProxyAPI management hubs",
  },
  {
    value: "claude",
    label: "claude",
    description: "Direct Claude OAuth / 5h block estimate",
  },
  {
    value: "prompt",
    label: "prompt",
    description: "Put the tokenmaxx kickoff prompt in the input box",
  },
  {
    value: "prompt edit",
    label: "prompt edit",
    description: "Edit the tokenmaxx kickoff prompt template",
  },
  {
    value: "prompt reset",
    label: "prompt reset",
    description: "Restore the default kickoff prompt template",
  },
  {
    value: "prompt path",
    label: "prompt path",
    description: "Show where the kickoff prompt template is saved",
  },
  { value: "--fresh", label: "--fresh", description: "Bypass snapshot cache" },
  {
    value: "--alerts",
    label: "--alerts",
    description: "Show active/deduplicated tokenmaxx alerts only",
  },
];

export interface PiTokenmaxxOptions {
  runner?: CommandRunner;
  ccstatBin?: string;
  minRefreshIntervalMs?: number;
  statusTimeoutMs?: number;
  commandTimeoutMs?: number;
  env?: Record<string, string | undefined>;
  now?: () => number;
}

/** Build a configurable Pi extension instance (enables deterministic unit testing). */
export function createPiTokenmaxxExtension(
  options: PiTokenmaxxOptions = {},
): (pi: PiExtensionAPI) => void {
  const runner = options.runner ?? runBoundedCommand;
  const env = options.env ?? process.env;
  const ccstatBin = options.ccstatBin ?? resolveCcstatBin(env);
  const minRefreshIntervalMs = Math.max(0, options.minRefreshIntervalMs ?? 45_000);
  const statusTimeoutMs = Math.max(200, options.statusTimeoutMs ?? 3_500);
  const commandTimeoutMs = Math.max(500, options.commandTimeoutMs ?? 10_000);
  const now = options.now ?? Date.now;

  return function registerPiTokenmaxx(pi: PiExtensionAPI): void {
    let lastRefreshAt = 0;
    let lastStatusText: string | null = null;
    let inFlight: Promise<string> | null = null;

    const refreshStatus = (
      ctx: PiExtensionContext | undefined,
      force: boolean = false,
    ): Promise<string> => {
      if (inFlight) {
        return inFlight;
      }

      const elapsed = now() - lastRefreshAt;
      if (!force && lastStatusText !== null && elapsed < minRefreshIntervalMs) {
        try {
          ctx?.ui?.setStatus?.(STATUS_KEY, lastStatusText);
        } catch {
          // status bar failures must never interrupt Pi turns
        }
        return Promise.resolve(lastStatusText);
      }

      inFlight = (async () => {
        try {
          const res = await fetchQuotaStatusline(runner, {
            ccstatBin,
            timeoutMs: statusTimeoutMs,
            env,
          });
          lastRefreshAt = now();
          lastStatusText = res.text;
          try {
            ctx?.ui?.setStatus?.(STATUS_KEY, res.text);
          } catch {
            // UI may already be shutting down
          }
          return res.text;
        } catch {
          const fallback = "quota: unavailable";
          lastStatusText = fallback;
          try {
            ctx?.ui?.setStatus?.(STATUS_KEY, fallback);
          } catch {
            // ignore UI errors
          }
          return fallback;
        } finally {
          inFlight = null;
        }
      })();

      return inFlight;
    };

    const scheduleBackgroundRefresh = (ctx: PiExtensionContext | undefined): void => {
      // Trigger non-blocking background refresh so turn_end / session_start never stall Pi.
      void refreshStatus(ctx, false).catch(() => {});
    };

    pi.on("session_start", (_event, ctx) => {
      scheduleBackgroundRefresh(ctx);
    });

    pi.on("turn_end", (_event, ctx) => {
      scheduleBackgroundRefresh(ctx);
    });

    pi.on("session_shutdown", (_event, ctx) => {
      lastRefreshAt = 0;
      lastStatusText = null;
      inFlight = null;
      try {
        ctx?.ui?.setStatus?.(STATUS_KEY, undefined);
      } catch {
        // ignore UI errors on shutdown
      }
    });

    const ccstatOpts = { ccstatBin, timeoutMs: commandTimeoutMs, env };

    const handlePromptCommand = async (
      action: ReturnType<typeof parsePromptCommandArgs>,
      ctx: PiExtensionContext,
    ): Promise<void> => {
      if (action === "invalid" || action === null) {
        ctx.ui.notify("Usage: /quota prompt [edit|reset|path]", "warning");
        return;
      }

      if (action === "render") {
        const res = await fetchKickoffPrompt(runner, ccstatOpts);
        if (!res.ok) {
          ctx.ui.notify(`${res.error}\n${res.hint}`, "error");
          return;
        }
        if (typeof ctx.ui.setEditorText === "function") {
          ctx.ui.setEditorText(res.data);
          ctx.ui.notify(
            "Tokenmaxx kickoff prompt is in the input box. Edit the template with /quota prompt edit.",
            "info",
          );
        } else {
          ctx.ui.notify(res.data, "info");
        }
        return;
      }

      const info = await fetchPromptTemplate(runner, ccstatOpts);
      if (!info.ok) {
        ctx.ui.notify(`${info.error}\n${info.hint}`, "error");
        return;
      }

      if (action === "path") {
        ctx.ui.notify(
          `${info.data.template_path}${info.data.custom ? "" : " (not created yet; the default applies)"}`,
          "info",
        );
        return;
      }

      if (action === "reset") {
        if (!info.data.custom) {
          ctx.ui.notify("The default kickoff prompt already applies.", "info");
          return;
        }
        if (
          typeof ctx.ui.confirm === "function" &&
          !(await ctx.ui.confirm(
            "Reset tokenmaxx prompt?",
            `Delete ${info.data.template_path} and use the default template again?`,
          ))
        ) {
          return;
        }
        const res = await resetPromptTemplate(runner, ccstatOpts);
        ctx.ui.notify(
          res.ok ? "Kickoff prompt reset to the default." : `${res.error}\n${res.hint}`,
          res.ok ? "info" : "error",
        );
        return;
      }

      // edit
      if (typeof ctx.ui.editor !== "function") {
        ctx.ui.notify(
          `This Pi build has no editor dialog. Edit ${info.data.template_path} directly, or run \`ccstat quota prompt edit\`.`,
          "warning",
        );
        return;
      }
      const edited = await ctx.ui.editor(
        "Tokenmaxx kickoff prompt ({{targets}} = windows to spend; empty = default)",
        info.data.template,
      );
      if (edited === undefined) {
        ctx.ui.notify("Kickoff prompt unchanged.", "info");
        return;
      }
      if (edited.trim() === info.data.template.trim()) {
        ctx.ui.notify("Kickoff prompt unchanged.", "info");
        return;
      }
      const res =
        edited.trim() === ""
          ? await resetPromptTemplate(runner, ccstatOpts)
          : await savePromptTemplate(runner, edited, ccstatOpts);
      if (!res.ok) {
        ctx.ui.notify(`${res.error}\n${res.hint}`, "error");
        return;
      }
      const hasTargets = edited.includes("{{targets}}");
      ctx.ui.notify(
        edited.trim() === ""
          ? "Kickoff prompt reset to the default."
          : hasTargets
            ? "Kickoff prompt saved. Herdr and other tokenmaxx integrations use it too."
            : "Kickoff prompt saved. It has no {{targets}}, so it won't list quota windows.",
        hasTargets || edited.trim() === "" ? "info" : "warning",
      );
    };

    pi.registerCommand("quota", {
      description:
        "Inspect live AI quota headroom and tokenmaxx recommendations; /quota prompt [edit] for the kickoff prompt",
      getArgumentCompletions: (prefix: string) => {
        const lower = prefix.trim().toLowerCase();
        return COMPLETION_OPTIONS.filter((opt) =>
          opt.value.toLowerCase().startsWith(lower),
        );
      },
      handler: async (rawArgs, ctx) => {
        const promptAction = parsePromptCommandArgs(rawArgs ?? "");
        if (promptAction !== null) {
          await handlePromptCommand(promptAction, ctx);
          return;
        }
        const parsed = parseQuotaCommandArgs(rawArgs ?? "");
        if (parsed.unknownTokens.length > 0) {
          ctx.ui.notify(
            `Unknown /quota argument(s): ${parsed.unknownTokens.join(", ")}\n` +
              "Usage: /quota [all|codex|antigravity|zai|cliproxy|claude] [--fresh] [--alerts]\n" +
              "       /quota prompt [edit|reset|path]",
            "warning",
          );
          return;
        }

        if (parsed.alertsOnly) {
          const res = await fetchQuotaJson<QuotaAlertsResponse>(runner, {
            ccstatBin,
            provider: parsed.provider,
            noCache: parsed.noCache,
            alertsOnly: true,
            timeoutMs: commandTimeoutMs,
            env,
          });
          if (!res.ok) {
            ctx.ui.notify(`${res.error}\n${res.hint}`, "error");
          } else {
            const level =
              res.data.alerts.length > 0 || res.data.provider_errors.length > 0
                ? "warning"
                : "info";
            ctx.ui.notify(formatAlertsReport(res.data), level);
          }
          void refreshStatus(ctx, parsed.noCache).catch(() => {});
          return;
        }

        const res = await fetchQuotaJson<QuotaSnapshot>(runner, {
          ccstatBin,
          provider: parsed.provider,
          noCache: parsed.noCache,
          alertsOnly: false,
          timeoutMs: commandTimeoutMs,
          env,
        });
        if (!res.ok) {
          ctx.ui.notify(`${res.error}\n${res.hint}`, "error");
        } else {
          const level =
            res.data.alerts.some((a) =>
              ["push_hard", "throttle", "exhausted"].includes(a.state),
            ) || res.data.provider_errors.length > 0
              ? "warning"
              : "info";
          ctx.ui.notify(formatQuotaReport(res.data), level);
        }
        void refreshStatus(ctx, parsed.noCache).catch(() => {});
      },
    });

    pi.registerTool({
      name: "get_quota_status",
      label: "Get Quota Status",
      description:
        "Inspect live remaining subscription quotas, reset countdowns, and tokenmaxx pacing recommendations (flagship/fast push vs tier upgrade vs throttling) across Codex, Antigravity (Gemini/3P), Z.ai, CLIProxyAPI, and Claude without consuming LLM tokens.",
      parameters: {
        type: "object",
        additionalProperties: false,
        properties: {
          provider: {
            type: "string",
            enum: ["all", "codex", "antigravity", "zai", "cliproxy", "claude"],
            description: "Provider filter (default: 'all')",
          },
          alerts_only: {
            type: "boolean",
            description:
              "When true, return only newly triggered deduplicated tokenmaxx alerts (default: false)",
          },
          no_cache: {
            type: "boolean",
            description:
              "When true, bypass snapshot cache and query live provider sources (default: false)",
          },
        },
      },
      execute: async (_id, params, signal) => {
        const providerRaw =
          typeof params.provider === "string" ? params.provider : "all";
        const provider: QuotaProviderFilter =
          normalizeProviderFilter(providerRaw) ?? "all";
        const alertsOnly = params.alerts_only === true;
        const noCache = params.no_cache === true;

        const res = alertsOnly
          ? await fetchQuotaJson<QuotaAlertsResponse>(runner, {
              ccstatBin,
              provider,
              noCache,
              alertsOnly: true,
              timeoutMs: commandTimeoutMs,
              signal,
              env,
            })
          : await fetchQuotaJson<QuotaSnapshot>(runner, {
              ccstatBin,
              provider,
              noCache,
              alertsOnly: false,
              timeoutMs: commandTimeoutMs,
              signal,
              env,
            });

        return buildToolResponse(res, alertsOnly);
      },
    });
  };
}

/** Default Pi Coding Agent extension registration hook. */
export default function piTokenmaxx(pi: PiExtensionAPI): void {
  createPiTokenmaxxExtension()(pi);
}

/** Named activation alias for loaders importing `{ activate }`. */
export const activate = piTokenmaxx;
