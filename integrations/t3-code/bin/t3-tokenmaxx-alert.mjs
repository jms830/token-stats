#!/usr/bin/env node

import {
  DEFAULT_T3_COOLDOWN_SECS,
  runT3AlertFlow,
} from "../lib/t3-alert.mjs";

function printHelp() {
  process.stdout.write(`t3-tokenmaxx-alert — Trigger T3 Code webhooks & t3code://new deep-link alerts from ccstat quota

Usage:
  t3-tokenmaxx-alert.mjs [--webhook-url <URL>] [--secret-env <ENV>] [--provider <name>]
                         [--target-provider <driver>] [--target-model <slug>] [--repo <path-or-url>]
                         [--scheme <t3code|t3code-dev>] [--notify-os] [--no-cache] [--no-cooldown]
                         [--cooldown-secs <n>] [--state-file <path>] [--dry-run]
`);
}

function parseFlags(argv) {
  const opts = {
    webhookUrl: null,
    secretEnv: "T3_TOKENMAXX_WEBHOOK_SECRET",
    signatureHeader: "X-Tokenmaxx-Signature",
    provider: null,
    targetProvider: null,
    targetModel: null,
    repo: null,
    scheme: "t3code",
    notifyOs: false,
    noCache: false,
    noCooldown: false,
    cooldownSecs: DEFAULT_T3_COOLDOWN_SECS,
    stateFile: null,
    dryRun: false,
    help: false,
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    switch (arg) {
      case "--webhook-url":
        opts.webhookUrl = argv[++i] ?? null;
        break;
      case "--secret-env":
        opts.secretEnv = argv[++i] ?? "T3_TOKENMAXX_WEBHOOK_SECRET";
        break;
      case "--signature-header":
        opts.signatureHeader = argv[++i] ?? "X-Tokenmaxx-Signature";
        break;
      case "--provider":
        opts.provider = argv[++i] ?? null;
        break;
      case "--target-provider":
        opts.targetProvider = argv[++i] ?? null;
        break;
      case "--target-model":
        opts.targetModel = argv[++i] ?? null;
        break;
      case "--repo":
        opts.repo = argv[++i] ?? null;
        break;
      case "--scheme":
        opts.scheme = argv[++i] ?? "t3code";
        break;
      case "--notify-os":
        opts.notifyOs = true;
        break;
      case "--no-cache":
        opts.noCache = true;
        break;
      case "--no-cooldown":
        opts.noCooldown = true;
        break;
      case "--cooldown-secs":
        opts.cooldownSecs = Math.max(1, Number(argv[++i]) || DEFAULT_T3_COOLDOWN_SECS);
        break;
      case "--state-file":
        opts.stateFile = argv[++i] ?? null;
        break;
      case "--dry-run":
        opts.dryRun = true;
        break;
      case "-h":
      case "--help":
        opts.help = true;
        break;
      default:
        throw new Error(`Unknown option: ${arg}`);
    }
  }
  return opts;
}

async function main() {
  const opts = parseFlags(process.argv.slice(2));
  if (opts.help) {
    printHelp();
    process.exit(0);
  }

  const secret = opts.secretEnv ? (process.env[opts.secretEnv]?.trim() || null) : null;
  const res = await runT3AlertFlow({
    webhookUrl: opts.webhookUrl,
    webhookSecret: secret,
    signatureHeader: opts.signatureHeader,
    provider: opts.provider,
    targetProvider: opts.targetProvider,
    targetModel: opts.targetModel,
    repo: opts.repo,
    scheme: opts.scheme,
    noCache: opts.noCache,
    noCooldown: opts.noCooldown,
    cooldownSecs: opts.cooldownSecs,
    statePath: opts.stateFile,
    dryRun: opts.dryRun,
    notifyOs: opts.notifyOs,
  });

  if (opts.dryRun) {
    process.stdout.write(
      `${JSON.stringify(
        {
          alerts: res.alertsTriggered.length,
          payload: res.payload,
        },
        null,
        2,
      )}\n`,
    );
    return;
  }

  if (res.delivered) {
    process.stdout.write(
      `Delivered T3 Code tokenmaxx alert (${res.alertsTriggered.length} window(s), webhookStatus=${res.webhookStatus ?? "n/a"}, osNotified=${res.osNotified}).\n`,
    );
  } else if (res.alertsTriggered.length > 0 && !res.error) {
    process.stdout.write(
      `Alerts ready (${res.alertsTriggered.length}) but no webhook URL or --notify-os specified. Deep link: ${res.payload?.deep_link}\n`,
    );
  }

  if (!res.ok) {
    process.stderr.write(`t3-tokenmaxx-alert error: ${res.error}\n`);
    process.exit(1);
  }
}

main().catch((err) => {
  process.stderr.write(`t3-tokenmaxx-alert error: ${err.message}\n`);
  process.exit(1);
});
