#!/usr/bin/env node

import {
  fetchQuotaSnapshot,
  renderPopupDashboard,
  runNotifyFlow,
  runStatuslineFlow,
  runSummaryFlow,
} from "../lib/tokenmaxx.mjs";

function printHelp() {
  process.stdout.write(`herdr-tokenmaxx — Herdr & Herdr Desktop integration for ccstat quota

Usage:
  herdr-tokenmaxx.mjs statusline [--provider <name>] [--max-len <n>] [--timeout-ms <ms>]
  herdr-tokenmaxx.mjs dashboard  [--provider <name>] [--no-cache] [--once] [--interval <secs>]
  herdr-tokenmaxx.mjs notify     [--provider <name>] [--no-cache] [--no-cooldown] [--dry-run]
                                 [--position <top-left|top-right|bottom-left|bottom-right>]
                                 [--sound <auto|none|done|request>]
  herdr-tokenmaxx.mjs summary    [--provider <name>] [--no-cache] [--dry-run] [--position <pos>]
  herdr-tokenmaxx.mjs watch      [--interval <secs>] [--provider <name>] [--dry-run]
                                 [--position <pos>] [--sound <auto|none|done|request>]
`);
}

function parseFlags(argv) {
  const opts = {
    provider: null,
    maxLen: 96,
    timeoutMs: 10000,
    intervalSecs: 30,
    noCache: false,
    noCooldown: false,
    dryRun: false,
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
        opts.maxLen = Number(argv[++i]) || 96;
        break;
      case "--timeout-ms":
        opts.timeoutMs = Number(argv[++i]) || 10000;
        break;
      case "--interval":
        opts.intervalSecs = Math.max(1, Number(argv[++i]) || 30);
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
  const paint = async (forceNoCache) => {
    const frame = await drawFrame(forceNoCache, statusMessage);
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
          dryRun: opts.dryRun,
          position: opts.position,
          sound: opts.sound,
          timeoutMs: opts.timeoutMs,
        });
        statusMessage = res.error
          ? `notify err: ${res.error}`
          : res.dispatched > 0
            ? `sent ${res.dispatched} notification(s)`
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
        timeoutMs: Math.min(opts.timeoutMs, 5000),
      });
      process.stdout.write(`${line}\n`);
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
        dryRun: opts.dryRun,
        position: opts.position,
        sound: opts.sound,
        timeoutMs: opts.timeoutMs,
      });
      if (opts.dryRun) {
        process.stdout.write(
          `${JSON.stringify(
            {
              alerts: res.notifications.length,
              notifications: res.notifications,
              provider_errors: res.providerErrors,
            },
            null,
            2,
          )}\n`,
        );
      } else if (res.dispatched > 0) {
        process.stdout.write(
          `Dispatched ${res.dispatched} Herdr notification(s).\n`,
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
      } else if (!res.ok) {
        process.stderr.write(`${res.error}\n`);
        process.exit(1);
      }
      break;
    }
    case "watch": {
      const intervalSecs = rest.includes("--interval") ? opts.intervalSecs : 300;
      let stopped = false;
      const onSignal = () => {
        stopped = true;
      };
      process.on("SIGINT", onSignal);
      process.on("SIGTERM", onSignal);

      while (!stopped) {
        const res = await runNotifyFlow({
          provider: opts.provider,
          noCache: opts.noCache,
          noCooldown: opts.noCooldown,
          dryRun: opts.dryRun,
          position: opts.position,
          sound: opts.sound,
          timeoutMs: opts.timeoutMs,
        });
        if (!res.ok) {
          process.stderr.write(`[tokenmaxx watch] ${res.error}\n`);
        } else if (opts.dryRun || res.dispatched > 0) {
          process.stdout.write(
            `[tokenmaxx watch] notifications=${res.notifications.length} dispatched=${res.dispatched}\n`,
          );
        }
        if (stopped) {
          break;
        }
        await new Promise((resolve) => setTimeout(resolve, intervalSecs * 1000));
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
