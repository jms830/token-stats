import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

import {
  MAX_HERDR_BODY_LEN,
  MAX_HERDR_STATUSLINE_LEN,
  MAX_HERDR_TITLE_LEN,
  coalesceAlertsToNotification,
  formatCompactSnapshotStatusline,
  formatResetCountdown,
  formatSidebarQuotaToken,
  formatPctText,
  formatStatusline,
  isEstimateBucket,
  mapAlertToNotification,
  mapSnapshotToSummaryNotification,
  parseHerdrNotificationResult,
  clipboardCommands,
  copyTextToClipboard,
  renderPopupDashboard,
  runCopyPromptFlow,
  runEditPromptFlow,
  runNotifyFlow,
  runStatuslineFlow,
  cacheNeedsCcstat,
  runSummaryFlow,
  runSyncSidebarFlow,
} from "../lib/tokenmaxx.mjs";

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PLUGIN_ROOT = path.resolve(__dirname, "..");
const BIN_PATH = path.join(PLUGIN_ROOT, "bin", "herdr-tokenmaxx.mjs");

function sampleSnapshot({ generatedAt = "2026-12-11T08:00:00Z" } = {}) {
  return {
    schema_version: 1,
    generated_at: generatedAt,
    stale_after_secs: 60,
    from_cache: true,
    buckets: [
      {
        id: "zai:tokens:7d",
        provider: "zai",
        account: "default",
        group: null,
        window_label: "7d",
        window_minutes: 10080,
        used_pct: 3.0,
        remaining_pct: 97.0,
        resets_at: "2026-12-13T10:00:00Z",
        resets_in_secs: 2 * 86400 + 2 * 3600,
        credits_balance: null,
        plan_type: "pro",
        source: "zai_coding_plan_api",
        fetched_at: generatedAt,
        pacing: {
          time_elapsed_pct: 70.0,
          time_remaining_pct: 30.0,
          surplus_pct: 67.0,
          burn_multiplier_needed: 3.2,
          state: "push_hard",
          recommendation: "zai 7d resets in 2d 2h with 97% left; push flagship / fast mode",
          suggested_action: "push_flagship_fast",
        },
      },
      {
        id: "antigravity:gemini-5h",
        provider: "antigravity",
        account: "default",
        group: "Gemini Models",
        window_label: "5h",
        window_minutes: 300,
        used_pct: 15.0,
        remaining_pct: 85.0,
        resets_at: "2026-12-11T11:30:00Z",
        resets_in_secs: 3 * 3600 + 30 * 60,
        credits_balance: 1200.5,
        plan_type: "pro",
        source: "antigravity_agy_cli",
        fetched_at: generatedAt,
        pacing: {
          time_elapsed_pct: 30.0,
          time_remaining_pct: 70.0,
          surplus_pct: 15.0,
          burn_multiplier_needed: 1.21,
          state: "on_pace",
          recommendation: "antigravity 5h on pace",
          suggested_action: "maintain",
        },
      },
      {
        id: "antigravity:3p-weekly",
        provider: "antigravity",
        account: "default",
        group: "Claude and GPT models",
        window_label: "7d",
        window_minutes: 10080,
        used_pct: 0.0,
        remaining_pct: 100.0,
        resets_at: null,
        resets_in_secs: null,
        credits_balance: null,
        plan_type: null,
        source: "antigravity_agy_cli",
        fetched_at: generatedAt,
        pacing: {
          state: "unknown",
          recommendation: "reset unknown",
          suggested_action: "maintain",
        },
      },
    ],
    alerts: [
      {
        alert_id: "zai:tokens:7d:push_hard",
        bucket_id: "zai:tokens:7d",
        provider: "zai",
        account: "default",
        window_label: "7d",
        state: "push_hard",
        suggested_action: "push_flagship_fast",
        headline: "[PUSH!] zai 7d (97% left, resets in 2d 2h)",
        detail: "zai 7d resets in 2d 2h with 97% left; push flagship / fast mode",
        remaining_pct: 97.0,
        resets_at: "2026-12-13T10:00:00Z",
        emitted_at: generatedAt,
      },
    ],
    provider_errors: [
      {
        provider: "cliproxy",
        message: "hub timeout",
        retryable: true,
      },
    ],
  };
}

test("manifest, example config, and executable permissions follow Herdr 0.9.1 schema", () => {
  const manifest = fs.readFileSync(path.join(PLUGIN_ROOT, "herdr-plugin.toml"), "utf8");
  assert.match(manifest, /id\s*=\s*"ccstat\.tokenmaxx"/);
  assert.match(manifest, /min_herdr_version\s*=\s*"0\.9\.1"/);
  assert.match(manifest, /\[\[startup\]\]/);
  assert.match(manifest, /\[\[events\]\]/);
  assert.match(manifest, /on\s*=\s*"workspace\.created"/);
  assert.match(manifest, /\[\[panes\]\]/);
  assert.match(manifest, /placement\s*=\s*"popup"/);
  assert.match(manifest, /width\s*=\s*"82%"/);
  assert.match(manifest, /height\s*=\s*"78%"/);
  assert.match(manifest, /id\s*=\s*"sync-sidebar"/);

  const exampleCfg = fs.readFileSync(path.join(PLUGIN_ROOT, "config.example.toml"), "utf8");
  assert.match(exampleCfg, /tab_bar_right\s*=\s*\[/);
  assert.match(exampleCfg, /type\s*=\s*"command"/);
  assert.match(exampleCfg, /\[ui\.toast\]/);
  assert.match(exampleCfg, /delivery\s*=\s*"herdr"/);

  const stat = fs.statSync(BIN_PATH);
  assert.notEqual(stat.mode & 0o111, 0, "herdr-tokenmaxx.mjs must be executable");
});

test("formatStatusline and compact cache statusline obey <= 78-char limit and recalculate resets", () => {
  const raw = "\u001b[32mzai 7d 97% left (2d 2h) [PUSH!]\u001b[0m  |   agy/gemini 5h 85% left   \n";
  assert.equal(
    formatStatusline(raw, 120),
    "zai 7d 97% left (2d 2h) [PUSH!] | agy/gemini 5h 85% left",
  );
  const defaultCap = formatStatusline(`${"x".repeat(95)}`, MAX_HERDR_STATUSLINE_LEN);
  assert.equal(Array.from(defaultCap).length, 78);
  assert.equal(formatStatusline("", 78), "quota: unavailable");

  const snap = sampleSnapshot({ generatedAt: "2026-12-11T08:00:00Z" });
  const nowMs = Date.parse("2026-12-11T08:01:00Z"); // 60s later -> resets_in_secs should drop dynamically
  const compact = formatCompactSnapshotStatusline(snap, { nowMs });
  assert.ok(Array.from(compact).length <= 78, `expected <= 78 chars, got: ${compact}`);
  assert.match(compact, /^zai 7d 97% \(2d 1h\) \[PUSH!\]/);

  const staleCompact = formatCompactSnapshotStatusline(snap, {
    nowMs: Date.parse("2026-12-11T08:10:00Z"), // > 3 * 60s
  });
  assert.ok(staleCompact.endsWith("[STALE]"));
  assert.ok(Array.from(staleCompact).length <= 78);
});

test("runStatuslineFlow uses fresh cache without spawning ccstat and falls back on stale/timeout", async () => {
  const freshSnap = sampleSnapshot({ generatedAt: "2026-12-11T08:00:00Z" });
  let spawnCount = 0;

  const freshOut = await runStatuslineFlow({
    cachePath: "/tmp/mock-cache.json",
    readFile: () => JSON.stringify(freshSnap),
    nowMs: Date.parse("2026-12-11T08:00:20Z"),
    execCommand: async () => {
      spawnCount += 1;
      return { ok: true, code: 0, stdout: "live", stderr: "" };
    },
  });
  assert.equal(spawnCount, 0, "fresh cache must avoid subprocess spawn");
  assert.match(freshOut, /zai 7d 97%/);

  // Stale cache triggers bounded ccstat attempt; on ccstat failure, renders [STALE] cache instead of failing
  const staleOut = await runStatuslineFlow({
    cachePath: "/tmp/mock-cache.json",
    readFile: () => JSON.stringify(freshSnap),
    nowMs: Date.parse("2026-12-11T08:08:00Z"),
    execCommand: async () => {
      spawnCount += 1;
      return { ok: false, code: 1, stdout: "", stderr: "timed out" };
    },
  });
  assert.equal(spawnCount, 1);
  assert.ok(staleOut.endsWith("[STALE]"), `expected [STALE] fallback, got: ${staleOut}`);
});

test("a fresh cache defers to ccstat when a window reset or the provider's rows were withheld", async () => {
  const now = Date.parse("2026-12-11T08:00:20Z");
  const row = (provider, resetsAt) => ({ provider, account: "a", window_label: "5h", resets_at: resetsAt });
  const current = { buckets: [row("omp", "2026-12-11T09:00:00Z")] };
  assert.equal(cacheNeedsCcstat(current, null, now), false);
  assert.equal(cacheNeedsCcstat({ buckets: [row("omp", "2026-12-11T08:00:00Z")] }, null, now), true);
  const withheld = { ...current, withheld_buckets: [row("claude", "2026-12-11T09:00:00Z")] };
  assert.equal(cacheNeedsCcstat(withheld, null, now), false);
  assert.equal(cacheNeedsCcstat(withheld, "all", now), false);
  assert.equal(cacheNeedsCcstat(withheld, "omp", now), false);
  assert.equal(cacheNeedsCcstat(withheld, "claude", now), true);

  let spawned = 0;
  const out = await runStatuslineFlow({
    cachePath: "/tmp/mock-cache.json",
    readFile: () => JSON.stringify({ ...sampleSnapshot({ generatedAt: "2026-12-11T08:00:00Z" }), withheld_buckets: withheld.withheld_buckets }),
    provider: "claude",
    nowMs: now,
    execCommand: async () => {
      spawned += 1;
      return { ok: true, code: 0, stdout: "claude 5h 40%", stderr: "" };
    },
  });
  assert.equal(spawned, 1);
  assert.match(out, /claude 5h 40%/);
});

test("formatResetCountdown prefers live resets_at over stale resets_in_secs", () => {
  const now = Date.parse("2026-12-11T08:00:00Z");
  assert.equal(formatResetCountdown(0, null, now), "now");
  assert.equal(formatResetCountdown(2700, null, now), "45m");
  assert.equal(formatResetCountdown(999999, "2026-12-11T10:15:00Z", now), "2h 15m");
  assert.equal(formatResetCountdown(null, null, now), "-");
});

test("renderPopupDashboard renders bars, recommendations, credits, and warnings", () => {
  const frame = renderPopupDashboard(sampleSnapshot(), {
    width: 96,
    statusMessage: "ready",
    nowMs: Date.parse("2026-12-11T08:00:00Z"),
  });
  assert.ok(frame.includes("ccstat · Tokenmaxx Quota · 3 bucket(s) · cached · 1 alert(s)"));
  assert.ok(frame.includes("PUSH!"));
  assert.ok(frame.includes("Credits: antigravity (Gemini Models) (pro) · 1200.50 remaining"));
  assert.ok(frame.includes("! cliproxy: hub timeout"));
});

test("mapAlertToNotification and coalesceAlertsToNotification enforce 80/240 bounds and single-line body", () => {
  const now = Date.parse("2026-12-11T08:00:00Z");
  const snap = sampleSnapshot();
  const pushAlert = snap.alerts[0];
  const single = mapAlertToNotification(pushAlert, { nowMs: now });
  assert.equal(single.sound, "request");
  assert.ok(Array.from(single.title).length <= MAX_HERDR_TITLE_LEN);
  assert.ok(Array.from(single.body).length <= MAX_HERDR_BODY_LEN);
  assert.ok(!single.body.includes("\n"));

  const multi = coalesceAlertsToNotification(
    [
      {
        ...pushAlert,
        bucket_id: "zai:tokens:7d",
        provider: "zai",
        state: "upgrade_tier",
        suggested_action: "upgrade_tier",
        remaining_pct: 72,
      },
      {
        ...pushAlert,
        bucket_id: "codex:default:5h",
        provider: "codex",
        window_label: "5h",
        state: "push_hard",
        suggested_action: "push_flagship_fast",
        remaining_pct: 91,
      },
    ],
    { nowMs: now },
  );
  assert.equal(multi.sound, "request");
  assert.match(multi.title, /Tokenmaxx PUSH!: 2 alerts — codex 5h \(91% left\)/);
  assert.match(multi.body, /PUSH! codex 5h 91% .*UPGRADE zai 7d 72%/);
  assert.ok(Array.from(multi.title).length <= MAX_HERDR_TITLE_LEN);
  assert.ok(Array.from(multi.body).length <= MAX_HERDR_BODY_LEN);
  assert.ok(!multi.body.includes("\n"));
});

test("parseHerdrNotificationResult distinguishes shown vs suppressed vs unverified", () => {
  assert.deepEqual(
    parseHerdrNotificationResult({
      ok: true,
      code: 0,
      stdout: JSON.stringify({ id: "1", result: { type: "notification_show", shown: true, reason: "shown" } }),
      stderr: "",
    }),
    { shown: true, suppressed: false, reason: "shown" },
  );
  assert.deepEqual(
    parseHerdrNotificationResult({
      ok: true,
      code: 0,
      stdout: JSON.stringify({ id: "1", result: { type: "notification_show", shown: false, reason: "disabled" } }),
      stderr: "",
    }),
    { shown: false, suppressed: true, reason: "disabled" },
  );
  assert.deepEqual(
    parseHerdrNotificationResult({ ok: true, code: 0, stdout: "", stderr: "" }),
    { shown: false, suppressed: true, reason: "unverified_output" },
  );
});

test("runNotifyFlow uses independent cooldown, coalesces alerts, and only persists when Herdr shows", async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "herdr-notify-state-"));
  const stateFile = path.join(tmp, "tui-alerts.json");
  const snap = sampleSnapshot();
  const secondAlert = {
    alert_id: "codex:default:5h:push_hard",
    bucket_id: "codex:default:5h",
    provider: "codex",
    account: "default",
    window_label: "5h",
    state: "push_hard",
    suggested_action: "push_flagship_fast",
    headline: "[PUSH!] codex 5h (90% left)",
    detail: "codex 5h surplus",
    remaining_pct: 90,
    resets_at: "2026-12-11T10:00:00Z",
    emitted_at: "2026-12-11T08:00:00Z",
  };
  const alertsPayload = JSON.stringify({
    schema_version: 1,
    alerts: [...snap.alerts, secondAlert],
    provider_errors: [],
  });

  try {
    // 1. Dry-run: must pass --no-cooldown --no-webhook, coalesce to 1, and NOT write stateFile
    const dryCalls = [];
    const dryRes = await runNotifyFlow({
      ccstatBin: "/fake/ccstat",
      herdrBin: "/fake/herdr",
      statePath: stateFile,
      dryRun: true,
      nowMs: Date.parse("2026-12-11T08:00:00Z"),
      execCommand: async (bin, args) => {
        dryCalls.push({ bin, args });
        return { ok: true, code: 0, stdout: alertsPayload, stderr: "" };
      },
    });
    assert.equal(dryRes.ok, true);
    assert.equal(dryRes.shown, 0);
    assert.equal(dryRes.notifications.length, 1);
    assert.equal(dryCalls.length, 1);
    assert.deepEqual(dryCalls[0].args, ["quota", "--alerts-only", "--json", "--no-cooldown", "--no-webhook"]);
    assert.equal(fs.existsSync(stateFile), false);

    // 2. Suppressed notification (shown: false, reason: "disabled"): must NOT write stateFile or increment shown
    const suppressedRes = await runNotifyFlow({
      ccstatBin: "/fake/ccstat",
      herdrBin: "/fake/herdr",
      statePath: stateFile,
      nowMs: Date.parse("2026-12-11T08:00:00Z"),
      execCommand: async (bin) => {
        if (bin === "/fake/ccstat") {
          return { ok: true, code: 0, stdout: alertsPayload, stderr: "" };
        }
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({ result: { type: "notification_show", shown: false, reason: "disabled" } }),
          stderr: "",
        };
      },
    });
    assert.equal(suppressedRes.ok, true);
    assert.equal(suppressedRes.shown, 0);
    assert.equal(suppressedRes.suppressed, 1);
    assert.equal(suppressedRes.reason, "disabled");
    assert.equal(fs.existsSync(stateFile), false);

    // 3. Delivered notification (shown: true): writes stateFile and enters cooldown
    const herdrCalls = [];
    const shownRes = await runNotifyFlow({
      ccstatBin: "/fake/ccstat",
      herdrBin: "/fake/herdr",
      statePath: stateFile,
      nowMs: Date.parse("2026-12-11T08:01:00Z"),
      execCommand: async (bin, args) => {
        if (bin === "/fake/ccstat") {
          return { ok: true, code: 0, stdout: alertsPayload, stderr: "" };
        }
        herdrCalls.push(args);
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({ result: { type: "notification_show", shown: true, reason: "shown" } }),
          stderr: "",
        };
      },
    });
    assert.equal(shownRes.shown, 1);
    assert.equal(shownRes.dispatched, 1);
    assert.equal(herdrCalls.length, 1);
    assert.equal(fs.existsSync(stateFile), true);

    // 4. Within cooldown (5m later): no herdr calls
    const cooldownRes = await runNotifyFlow({
      ccstatBin: "/fake/ccstat",
      herdrBin: "/fake/herdr",
      statePath: stateFile,
      nowMs: Date.parse("2026-12-11T08:06:00Z"),
      execCommand: async (bin) => {
        if (bin === "/fake/ccstat") {
          return { ok: true, code: 0, stdout: alertsPayload, stderr: "" };
        }
        throw new Error("should not call herdr during cooldown");
      },
    });
    assert.equal(cooldownRes.shown, 0);
    assert.equal(cooldownRes.reason, "cooldown");

    // 5. Reset rollover bypasses cooldown immediately
    const rolledAlerts = JSON.stringify({
      schema_version: 1,
      alerts: [{ ...secondAlert, resets_at: "2026-12-11T15:00:00Z" }],
      provider_errors: [],
    });
    const rolloverRes = await runNotifyFlow({
      ccstatBin: "/fake/ccstat",
      herdrBin: "/fake/herdr",
      statePath: stateFile,
      nowMs: Date.parse("2026-12-11T08:07:00Z"),
      execCommand: async (bin) => {
        if (bin === "/fake/ccstat") {
          return { ok: true, code: 0, stdout: rolledAlerts, stderr: "" };
        }
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({ result: { type: "notification_show", shown: true, reason: "shown" } }),
          stderr: "",
        };
      },
    });
    assert.equal(rolloverRes.shown, 1);
    assert.equal(rolloverRes.alertsTriggered.length, 1);
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test("runSummaryFlow and runSyncSidebarFlow build verified single-line and workspace metadata args", async () => {
  const snap = sampleSnapshot();
  const note = mapSnapshotToSummaryNotification(snap);
  assert.equal(note.sound, "none");
  assert.ok(!note.body.includes("\n"), "summary body must be single line");
  assert.ok(Array.from(note.body).length <= MAX_HERDR_BODY_LEN);

  const token = formatSidebarQuotaToken(snap, {
    nowMs: Date.parse("2026-12-11T08:00:00Z"),
  });
  assert.equal(token, "PUSH! zai 7d 97% (2d 2h)");

  const syncCalls = [];
  const syncRes = await runSyncSidebarFlow({
    ccstatBin: "/fake/ccstat",
    herdrBin: "/fake/herdr",
    cachePath: "/nonexistent-cache.json",
    readFile: () => {
      throw new Error("no cache");
    },
    nowMs: Date.parse("2026-12-11T08:00:00Z"),
    execCommand: async (bin, args) => {
      syncCalls.push({ bin, args });
      if (bin === "/fake/ccstat") {
        return { ok: true, code: 0, stdout: JSON.stringify(snap), stderr: "" };
      }
      if (args[0] === "api") {
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({ workspaces: [{ id: "ws-1" }, { id: "ws-2" }] }),
          stderr: "",
        };
      }
      return { ok: true, code: 0, stdout: "{}", stderr: "" };
    },
  });
  assert.equal(syncRes.ok, true);
  assert.equal(syncRes.updated, 2);
  assert.equal(syncCalls.filter((c) => c.args[0] === "workspace").length, 2);

  const summaryRes = await runSummaryFlow({
    ccstatBin: "/fake/ccstat",
    herdrBin: "/fake/herdr",
    execCommand: async (bin) => {
      if (bin === "/fake/ccstat") {
        return { ok: true, code: 0, stdout: JSON.stringify(snap), stderr: "" };
      }
      return {
        ok: true,
        code: 0,
        stdout: JSON.stringify({ result: { shown: true, reason: "shown" } }),
        stderr: "",
      };
    },
  });
  assert.equal(summaryRes.shown, 1);
});

test("CLI subprocess executes cleanly against mocked ccstat and herdr binaries", async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "herdr-tokenmaxx-test-"));
  const snapFile = path.join(tmp, "snapshot.json");
  const alertsFile = path.join(tmp, "alerts.json");
  const cacheFile = path.join(tmp, "cache-snapshot.json");
  const stateFile = path.join(tmp, "tui-alerts.json");
  const logFile = path.join(tmp, "herdr-calls.jsonl");
  const fakeCcstat = path.join(tmp, "ccstat");
  const fakeHerdr = path.join(tmp, "herdr");

  const snap = sampleSnapshot({ generatedAt: new Date(Date.now() - 10_000).toISOString() });
  fs.writeFileSync(snapFile, JSON.stringify(snap), "utf8");
  fs.writeFileSync(cacheFile, JSON.stringify(snap), "utf8");
  fs.writeFileSync(
    alertsFile,
    JSON.stringify({ schema_version: 1, alerts: snap.alerts, provider_errors: [] }),
    "utf8",
  );

  fs.writeFileSync(
    fakeCcstat,
    `#!/usr/bin/env node
const fs = require("node:fs");
const args = process.argv.slice(2);
if (args.includes("--statusline")) {
  process.stdout.write("zai 7d 97% left (2d 2h) [PUSH!] | agy/gemini 5h 85% left (3h 30m) [OK]\\n");
  process.exit(0);
}
if (args.includes("--alerts-only")) {
  process.stdout.write(fs.readFileSync(process.env.MOCK_ALERTS_FILE, "utf8"));
  process.exit(0);
}
process.stdout.write(fs.readFileSync(process.env.MOCK_SNAP_FILE, "utf8"));
`,
    "utf8",
  );

  fs.writeFileSync(
    fakeHerdr,
    `#!/usr/bin/env node
const fs = require("node:fs");
fs.appendFileSync(process.env.MOCK_HERDR_LOG, JSON.stringify(process.argv.slice(2)) + "\\n");
process.stdout.write(JSON.stringify({ id: "1", result: { type: "notification_show", shown: true, reason: "shown" } }) + "\\n");
`,
    "utf8",
  );

  fs.chmodSync(fakeCcstat, 0o755);
  fs.chmodSync(fakeHerdr, 0o755);

  const env = {
    ...process.env,
    CCSTAT_BIN: fakeCcstat,
    HERDR_BIN_PATH: fakeHerdr,
    CCSTAT_QUOTA_CACHE_PATH: cacheFile,
    HERDR_TOKENMAXX_STATE_PATH: stateFile,
    MOCK_SNAP_FILE: snapFile,
    MOCK_ALERTS_FILE: alertsFile,
    MOCK_HERDR_LOG: logFile,
  };

  try {
    const statusRes = await execFileAsync(BIN_PATH, ["statusline"], { env });
    assert.match(statusRes.stdout, /zai 7d 97%/);
    assert.ok(Array.from(statusRes.stdout.trim()).length <= 78);

    const dashRes = await execFileAsync(BIN_PATH, ["dashboard", "--once"], { env });
    assert.match(dashRes.stdout, /Tokenmaxx Quota/);

    const notifyRes = await execFileAsync(BIN_PATH, ["notify"], { env });
    assert.match(notifyRes.stdout, /Displayed 1 Herdr notification/);

    // Subsequent notify within cooldown -> suppressed locally, zero extra herdr calls
    const secondNotify = await execFileAsync(BIN_PATH, ["notify"], { env });
    assert.equal(secondNotify.stdout, "");

    const recorded = fs
      .readFileSync(logFile, "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l));
    assert.equal(recorded.length, 1);
    assert.equal(recorded[0][0], "notification");
    assert.equal(recorded[0][1], "show");
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});

test("estimate buckets are labelled /est and unknown percentages render n/a, never 0%", () => {
  const nowMs = Date.parse("2026-12-11T08:00:00Z");
  const snap = {
    schema_version: 1,
    generated_at: "2026-12-11T08:00:00Z",
    stale_after_secs: 60,
    from_cache: false,
    buckets: [
      {
        id: "claude:local:5h",
        provider: "claude",
        account: "default",
        group: "local-est",
        window_label: "5h",
        used_pct: 20,
        remaining_pct: 80,
        resets_at: "2026-12-11T10:00:00Z",
        plan_type: "est",
        source: "claude_local_5h_block_estimate",
        pacing: { state: "on_track", suggested_action: "none" },
      },
      {
        id: "zai:default:7d",
        provider: "zai",
        account: "default",
        window_label: "7d",
        used_pct: null,
        remaining_pct: null,
        pacing: { state: "on_track", suggested_action: "none" },
      },
    ],
    alerts: [],
    provider_errors: [],
  };

  assert.equal(isEstimateBucket(snap.buckets[0]), true);
  assert.equal(isEstimateBucket({ bucket_id: "claude:local:5h" }), true);
  assert.equal(formatPctText(null), "n/a");
  assert.equal(formatPctText(0), "0%");

  const compact = formatCompactSnapshotStatusline(snap, { nowMs });
  assert.match(compact, /^claude\/est 5h 80% /);
  assert.match(compact, /zai 7d n\/a/);
  assert.doesNotMatch(compact, /zai 7d 0%/);

  const frame = renderPopupDashboard(snap, { width: 96, nowMs });
  assert.ok(frame.includes("claude/est"), frame);
  assert.ok(frame.includes("n/a"), frame);

  const alertNote = mapAlertToNotification(
    {
      alert_id: "a1",
      bucket_id: "claude:local:5h",
      provider: "claude",
      account: "default",
      window_label: "5h",
      state: "exhausted",
      suggested_action: "switch_provider",
      headline: "claude 5h exhausted",
      detail: "estimate",
      remaining_pct: 0,
    },
    { nowMs },
  );
  assert.match(alertNote.title, /claude\/est 5h \(0% left\)/);
});

test("statusline tags model-scoped Claude windows", () => {
  const nowMs = Date.parse("2026-12-15T17:20:00Z");
  const snap = {
    schema_version: 1,
    generated_at: "2026-12-15T17:20:00Z",
    stale_after_secs: 60,
    buckets: [
      { id: "claude:default:7d", provider: "claude", account: "default", window_label: "7d", remaining_pct: 66, pacing: { state: "on_track" } },
      { id: "claude:default:7d-fable", provider: "claude", account: "default", group: "fable", window_label: "7d", remaining_pct: 95.7, pacing: { state: "on_track" } },
    ],
    alerts: [],
    provider_errors: [],
  };
  const line = formatCompactSnapshotStatusline(snap, { nowMs, maxLen: 78 });
  assert.match(line, /claude\/fable 7d 96%/);
  assert.match(line, /claude 7d 66%/);
});

test("copy-prompt renders through ccstat, copies, and confirms with a Herdr toast", async () => {
  const calls = [];
  const prompt = "Go now:\n- claude (default/7d · fable): 96% left, resets in 10h — Push flagship / fast mode\nApproved repos only.";
  const execCommand = async (bin, args) => {
    calls.push([bin, ...args]);
    if (args[0] === "quota") return { ok: true, code: 0, stdout: `${prompt}\n`, stderr: "" };
    return { ok: true, code: 0, stdout: "{}", stderr: "" };
  };
  let copied = null;
  const res = await runCopyPromptFlow({
    execCommand,
    copy: async (text) => {
      copied = text;
      return "pbcopy";
    },
    ccstatBin: "ccstat",
    herdrBin: "herdr",
  });
  assert.equal(res.ok, true);
  assert.equal(copied, prompt);
  assert.deepEqual(calls[0], ["ccstat", "quota", "prompt"]);
  const toast = calls[1];
  assert.equal(toast[0], "herdr");
  assert.equal(toast[3], "Tokenmaxx: kickoff prompt copied");
  assert.match(toast[5], /^claude \(default\/7d · fable\): 96% left/);

  const failed = await runCopyPromptFlow({
    execCommand: async () => ({ ok: false, code: 2, stdout: "", stderr: "unrecognized subcommand 'prompt'" }),
    copy: async () => "pbcopy",
  });
  assert.equal(failed.ok, false);
  assert.match(failed.error, /prompt/);
});

test("clipboard falls back through the Linux tools and reports none when all fail", async () => {
  assert.deepEqual(clipboardCommands("darwin"), [["pbcopy", []]]);
  const tried = [];
  const used = await copyTextToClipboard("hi", {
    platform: "linux",
    write: async (bin) => {
      tried.push(bin);
      return bin === "xclip";
    },
  });
  assert.equal(used, "xclip");
  assert.deepEqual(tried, ["wl-copy", "xclip"]);
  assert.equal(await copyTextToClipboard("hi", { platform: "linux", write: async () => false }), null);
});

test("edit-prompt hands the terminal to ccstat quota prompt edit", () => {
  let seen = null;
  const ok = runEditPromptFlow({
    ccstatBin: "/x/ccstat",
    spawnImpl: (bin, args, opts) => {
      seen = { bin, args, stdio: opts.stdio };
      return { status: 0 };
    },
  });
  assert.equal(ok.ok, true);
  assert.deepEqual(seen, { bin: "/x/ccstat", args: ["quota", "prompt", "edit"], stdio: "inherit" });
  const bad = runEditPromptFlow({ spawnImpl: () => ({ error: new Error("ENOENT") }) });
  assert.equal(bad.ok, false);
});
