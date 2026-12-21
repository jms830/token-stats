#!/usr/bin/env node

import {
  DEFAULT_COOLDOWN_SECS,
  MAX_HERDR_STATUSLINE_LEN,
  fetchQuotaSnapshot,
  renderPopupDashboard,
  runCopyPromptFlow,
  runEditPromptFlow,
  runNotifyFlow,
  runStatuslineFlow,
  runSummaryFlow,
  runSyncSidebarFlow,
} from "../lib/tokenmaxx.mjs";

function printHelp() {
  process.stdout.write(`herdr-tokenmaxx — Herdr TUI (0.9.1+) integration for ccstat quota

Usage:
  herdr-tokenmaxx.mjs statusline   [--provider <name>] [--max-len <n>] [--timeout-ms <ms>]
  herdr-tokenmaxx.mjs sync-sidebar [--workspace <id>] [--ttl-ms <ms>] [--no-cache] [--dry-run] [--quiet]
  herdr-tokenmaxx.mjs dashboard    [--provider <name>] [--no-cache] [--once] [--interval <secs>]
  herdr-tokenmaxx.mjs notify       [--provider <name>] [--no-cache] [--no-cooldown] [--cooldown-secs <n>]
                                   [--state-file <path>] [--dry-run] [--wake-desktop] [--notify-os]
                                   [--position <top-left|top-right|bottom-left|bottom-right>]
                                   [--sound <auto|none|done|request>]
  herdr-tokenmaxx.mjs summary      [--provider <name>] [--no-cache] [--dry-run] [--position <pos>]
  herdr-tokenmaxx.mjs copy-prompt  [--position <pos>] [--dry-run]
  herdr-tokenmaxx.mjs edit-prompt
  herdr-tokenmaxx.mjs watch        [--interval <secs>] [--provider <name>] [--dry-run]
                                   [--wake-desktop] [--notify-os] [--position <pos>] [--sound <mode>]
`);
}

function parseFlags(argv) {
  const opts = {
    provider: null,
    maxLen: MAX_HERDR_STATUSLINE_LEN,
    timeoutMs: 10000,
    intervalSecs: 30,
    cooldownSecs: DEFAULT_COOLDOWN_SECS,
    stateFile: null,
    workspaceId: null,
    ttlMs: 90000,
    noCache: false,
    noCooldown: false,
    dryRun: false,
    quiet: false,
    wakeDesktop: false,
    notifyOs: false,
    once: false,
    position: "top-right",
    sound: "auto",
  };

  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    switch (arg) {
      case "--provider":
        opts.provider = argv[++i] ?? null;
        break;
      case "--max-len":
        opts.maxLen = Math.min(
          MAX_HERDR_STATUSLINE_LEN,
          Number(argv[++i]) || MAX_HERDR_STATUSLINE_LEN,
        );
        break;
      case "--timeout-ms":
        opts.timeoutMs = Number(argv[++i]) || 10000;
        break;
      case "--interval":
        opts.intervalSecs = Math.max(1, Number(argv[++i]) || 30);
        break;
      case "--cooldown-secs":
        opts.cooldownSecs = Math.max(1, Number(argv[++i]) || DEFAULT_COOLDOWN_SECS);
        break;
      case "--state-file":
        opts.stateFile = argv[++i] ?? null;
        break;
      case "--workspace":
        opts.workspaceId = argv[++i] ?? null;
        break;
      case "--ttl-ms":
        opts.ttlMs = Math.max(5000, Number(argv[++i]) || 90000);
        break;
      case "--no-cache":
        opts.noCache = true;
        break;
      case "--no-cooldown":
        opts.noCooldown = true;
        break;
      case "--dry-run":
        opts.dryRun = true;
        break;
      case "--quiet":
        opts.quiet = true;
        break;
      case "--wake-desktop":
        opts.wakeDesktop = true;
        break;
      case "--notify-os":
        opts.notifyOs = true;
        break;
      case "--once":
        opts.once = true;
        break;
      case "--position":
        opts.position = argv[++i] ?? "top-right";
        break;
      case "--sound":
        opts.sound = argv[++i] ?? "auto";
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

async function runDashboard(opts) {
  const isTty = Boolean(process.stdout.isTTY && process.stdin.isTTY);
  const drawFrame = async (forceNoCache, statusMessage = "") => {
    const width = process.stdout.columns || 98;
    try {
      const snapshot = await fetchQuotaSnapshot({
        provider: opts.provider,
        noCache: forceNoCache,
        timeoutMs: opts.timeoutMs,
      });
      return renderPopupDashboard(snapshot, { width, statusMessage });
    } catch (err) {
      return `Tokenmaxx Quota — error loading snapshot\n${err.message}`;
    }
  };

  if (opts.once || !isTty) {
    const frame = await drawFrame(opts.noCache);
    process.stdout.write(`${frame}\n`);
    return;
  }

  let statusMessage = "";
  let renderSeq = 0;
  let appliedSeq = 0;

  const paint = async (forceNoCache) => {
    const seq = ++renderSeq;
    const frame = await drawFrame(forceNoCache, statusMessage);
    if (seq < appliedSeq) {
      return;
    }
    appliedSeq = seq;
    process.stdout.write(`\x1b[2J\x1b[H${frame}\n`);
  };

  await paint(opts.noCache);

  await new Promise((resolve) => {
    let closed = false;
    const intervalHandle = setInterval(() => {
      paint(false).catch(() => {});
    }, opts.intervalSecs * 1000);

    const cleanup = () => {
      if (closed) {
        return;
      }
      closed = true;
      clearInterval(intervalHandle);
      if (process.stdin.isTTY) {
        process.stdin.setRawMode(false);
      }
      process.stdin.pause();
      process.stdout.write("\n");
      resolve();
    };

    process.stdin.setRawMode(true);
    process.stdin.resume();
    process.stdin.setEncoding("utf8");

    process.stdin.on("data", async (chunk) => {
      if (chunk === "q" || chunk === "\u0003" || chunk === "\u001b") {
        cleanup();
        return;
      }
      if (chunk === "r" || chunk === "R") {
        statusMessage = "refreshed live";
        await paint(true);
        return;
      }
      if (chunk === "n" || chunk === "N") {
        const res = await runNotifyFlow({
          provider: opts.provider,
          noCache: true,
          noCooldown: opts.noCooldown,
          cooldownSecs: opts.cooldownSecs,
          statePath: opts.stateFile,
          dryRun: opts.dryRun,
          wakeDesktop: opts.wakeDesktop,
          notifyOs: opts.notifyOs,
          position: opts.position,
          sound: opts.sound,
          timeoutMs: opts.timeoutMs,
        });
        statusMessage = res.error
          ? `notify err: ${res.error}`
          : res.shown > 0
            ? "sent Herdr notification"
            : res.suppressed > 0
              ? `suppressed (${res.reason})`
              : "no new alerts to send";
        await paint(false);
      }
    });

    process.on("SIGINT", cleanup);
    process.on("SIGTERM", cleanup);
  });
}

async function main() {
  const [subcommand, ...rest] = process.argv.slice(2);
  if (!subcommand || subcommand === "-h" || subcommand === "--help") {
    printHelp();
    process.exit(0);
  }

  const opts = parseFlags(rest);
  if (opts.help) {
    printHelp();
    process.exit(0);
  }

  switch (subcommand) {
    case "statusline": {
      const line = await runStatuslineFlow({
        provider: opts.provider,
        maxLen: opts.maxLen,
        timeoutMs: Math.min(opts.timeoutMs, 3000),
      });
      process.stdout.write(`${line}\n`);
      break;
    }
    case "sync-sidebar": {
      const res = await runSyncSidebarFlow({
        workspaceId: opts.workspaceId,
        ttlMs: opts.ttlMs,
        noCache: opts.noCache,
        dryRun: opts.dryRun,
        timeoutMs: opts.timeoutMs,
      });
      if (!opts.quiet) {
        if (opts.dryRun) {
          process.stdout.write(`${JSON.stringify(res, null, 2)}\n`);
        } else {
          process.stdout.write(
            `Synced sidebar $quota token ("${res.token ?? ""}") across ${res.updated} workspace(s).\n`,
          );
        }
      }
      if (!res.ok && !opts.quiet) {
        process.stderr.write(`${res.error}\n`);
        process.exit(1);
      }
      break;
    }
    case "dashboard": {
      await runDashboard(opts);
      break;
    }
    case "notify": {
      const res = await runNotifyFlow({
        provider: opts.provider,
        noCache: opts.noCache,
        noCooldown: opts.noCooldown,
        cooldownSecs: opts.cooldownSecs,
        statePath: opts.stateFile,
        dryRun: opts.dryRun,
        wakeDesktop: opts.wakeDesktop,
        notifyOs: opts.notifyOs,
        position: opts.position,
        sound: opts.sound,
        timeoutMs: opts.timeoutMs,
      });
      if (opts.dryRun) {
        process.stdout.write(
          `${JSON.stringify(
            {
              alerts: res.alertsTriggered.length,
              notifications: res.notifications,
              provider_errors: res.providerErrors,
            },
            null,
            2,
          )}\n`,
        );
      } else if (res.shown > 0) {
        process.stdout.write(
          `Displayed ${res.shown} Herdr notification(s) (${res.alertsTriggered.length} alert(s)).\n`,
        );
      } else if (res.suppressed > 0 && !opts.quiet) {
        process.stderr.write(
          `Herdr suppressed notification (reason: ${res.reason}).\n`,
        );
      }
      if (!res.ok) {
        process.stderr.write(`${res.error}\n`);
        process.exit(1);
      }
      break;
    }
    case "summary": {
      const res = await runSummaryFlow({
        provider: opts.provider,
        noCache: opts.noCache,
        dryRun: opts.dryRun,
        position: opts.position,
        timeoutMs: opts.timeoutMs,
      });
      if (opts.dryRun) {
        process.stdout.write(`${JSON.stringify(res.notification, null, 2)}\n`);
      } else if (res.suppressed > 0 && res.ok) {
        process.stderr.write(
          `Herdr suppressed summary notification (reason: ${res.reason}).\n`,
        );
      } else if (!res.ok) {
        process.stderr.write(`${res.error}\n`);
        process.exit(1);
      }
      break;
    }
    case "copy-prompt": {
      const res = await runCopyPromptFlow({
        position: opts.position,
        dryRun: opts.dryRun,
        timeoutMs: opts.timeoutMs,
      });
      if (opts.dryRun && res.prompt) {
        process.stdout.write(`${res.prompt}\n`);
      } else if (res.ok && !opts.quiet) {
        process.stdout.write(`Copied the kickoff prompt with ${res.copiedWith}.\n`);
      }
      if (!res.ok) {
        process.stderr.write(`${res.error}\n`);
        process.exit(1);
      }
      break;
    }
    case "edit-prompt": {
      const res = runEditPromptFlow();
      if (!res.ok) {
        process.stderr.write(`${res.error}\n`);
        process.exit(1);
      }
      break;
    }
    case "watch": {
      const intervalSecs = rest.includes("--interval") ? opts.intervalSecs : 300;
      let stopped = false;
      let wakeTimer = null;
      let wakeResolve = null;

      const onSignal = () => {
        stopped = true;
        if (wakeTimer) {
          clearTimeout(wakeTimer);
          wakeTimer = null;
        }
        if (wakeResolve) {
          wakeResolve();
          wakeResolve = null;
        }
      };
      process.on("SIGINT", onSignal);
      process.on("SIGTERM", onSignal);

      while (!stopped) {
        const res = await runNotifyFlow({
          provider: opts.provider,
          noCache: opts.noCache,
          noCooldown: opts.noCooldown,
          cooldownSecs: opts.cooldownSecs,
          statePath: opts.stateFile,
          dryRun: opts.dryRun,
          wakeDesktop: opts.wakeDesktop,
          notifyOs: opts.notifyOs,
          position: opts.position,
          sound: opts.sound,
          timeoutMs: opts.timeoutMs,
        });
        if (!res.ok) {
          process.stderr.write(`[tokenmaxx watch] ${res.error}\n`);
        } else if (opts.dryRun || res.shown > 0 || res.suppressed > 0) {
          process.stdout.write(
            `[tokenmaxx watch] alerts=${res.alertsTriggered.length} shown=${res.shown} suppressed=${res.suppressed} reason=${res.reason}\n`,
          );
        }
        if (stopped) {
          break;
        }
        await new Promise((resolve) => {
          wakeResolve = resolve;
          wakeTimer = setTimeout(() => {
            wakeTimer = null;
            wakeResolve = null;
            resolve();
          }, intervalSecs * 1000);
        });
      }
      break;
    }
    default:
      throw new Error(`Unknown subcommand "${subcommand}". Run with --help for usage.`);
  }
}

main().catch((err) => {
  process.stderr.write(`herdr-tokenmaxx error: ${err.message}\n`);
  process.exit(1);
});
