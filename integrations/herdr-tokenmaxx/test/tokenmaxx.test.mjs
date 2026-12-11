import assert from "node:assert/strict";
import { execFile } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

import {
  formatResetCountdown,
  formatStatusline,
  mapAlertToNotification,
  mapSnapshotToSummaryNotification,
  renderPopupDashboard,
  runNotifyFlow,
  runStatuslineFlow,
  runSummaryFlow,
} from "../lib/tokenmaxx.mjs";

const execFileAsync = promisify(execFile);
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const PLUGIN_ROOT = path.resolve(__dirname, "..");
const BIN_PATH = path.join(PLUGIN_ROOT, "bin", "herdr-tokenmaxx.mjs");

function sampleSnapshot() {
  return {
    schema_version: 1,
    generated_at: "2026-12-11T08:00:00Z",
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
        fetched_at: "2026-12-11T08:00:00Z",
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
        fetched_at: "2026-12-11T08:00:00Z",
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
        fetched_at: "2026-12-11T08:00:00Z",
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
        emitted_at: "2026-12-11T08:00:00Z",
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

test("manifest and executable permissions are valid", () => {
  const manifestPath = path.join(PLUGIN_ROOT, "herdr-plugin.toml");
  const manifest = fs.readFileSync(manifestPath, "utf8");
  assert.match(manifest, /id\s*=\s*"ccstat\.tokenmaxx"/);
  assert.match(manifest, /min_herdr_version\s*=\s*"0\.8\.0"/);
  assert.match(manifest, /\[\[panes\]\]/);
  assert.match(manifest, /placement\s*=\s*"popup"/);
  assert.match(manifest, /id\s*=\s*"dashboard"/);
  assert.match(manifest, /id\s*=\s*"check-alerts"/);
  assert.match(manifest, /id\s*=\s*"notify-summary"/);

  const stat = fs.statSync(BIN_PATH);
  assert.notEqual(stat.mode & 0o111, 0, "herdr-tokenmaxx.mjs must be executable");
});

test("formatStatusline strips ANSI, normalizes whitespace, and bounds length", () => {
  const raw = "\u001b[32mzai 7d 97% left (2d 2h) [PUSH!]\u001b[0m  |   agy/gemini 5h 85% left   \n";
  assert.equal(
    formatStatusline(raw, 120),
    "zai 7d 97% left (2d 2h) [PUSH!] | agy/gemini 5h 85% left",
  );
  const truncated = formatStatusline(raw, 24);
  assert.equal(Array.from(truncated).length, 24);
  assert.ok(truncated.endsWith("…"));
  assert.equal(formatStatusline("", 96), "quota: unavailable");
});

test("formatResetCountdown handles seconds, ISO dates, and nulls", () => {
  const now = Date.parse("2026-12-11T08:00:00Z");
  assert.equal(formatResetCountdown(0, null, now), "now");
  assert.equal(formatResetCountdown(2700, null, now), "45m");
  assert.equal(formatResetCountdown(null, "2026-12-11T10:15:00Z", now), "2h 15m");
  assert.equal(formatResetCountdown(null, null, now), "-");
});

test("renderPopupDashboard renders bars, recommendations, credits, and warnings", () => {
  const frame = renderPopupDashboard(sampleSnapshot(), {
    width: 96,
    statusMessage: "ready",
  });
  assert.ok(frame.includes("ccstat · Tokenmaxx Quota · 3 bucket(s) · cached · 1 alert(s)"));
  assert.ok(frame.includes("zai"));
  assert.ok(frame.includes("7d (pro)"));
  assert.ok(frame.includes("PUSH!"));
  assert.ok(frame.includes("antigravity (Gemini Models)"));
  assert.ok(frame.includes("█"));
  assert.ok(frame.includes("Recommendations:"));
  assert.ok(frame.includes("Push flagship / fast mode"));
  assert.ok(frame.includes("Credits: antigravity (Gemini Models) (pro) · 1200.50 remaining"));
  assert.ok(frame.includes("! cliproxy: hub timeout"));
  assert.ok(frame.includes("[r] refresh"));
  assert.ok(frame.includes("ready"));
});

test("mapAlertToNotification produces valid herdr notification show args and sounds", () => {
  const now = Date.parse("2026-12-11T08:00:00Z");
  const pushAlert = sampleSnapshot().alerts[0];
  const pushNote = mapAlertToNotification(pushAlert, { nowMs: now });
  assert.equal(pushNote.sound, "request");
  assert.equal(pushNote.title, "Tokenmaxx PUSH!: zai 7d (97% left)");
  assert.match(pushNote.body, /Action: Push flagship \/ fast mode \(resets in 2d 2h\)/);
  assert.deepEqual(pushNote.args, [
    "notification",
    "show",
    pushNote.title,
    "--body",
    pushNote.body,
    "--position",
    "top-right",
    "--sound",
    "request",
  ]);

  const upgradeNote = mapAlertToNotification(
    {
      ...pushAlert,
      provider: "codex",
      account: "team-a",
      state: "upgrade_tier",
      suggested_action: "upgrade_tier",
      remaining_pct: 80,
      resets_at: null,
    },
    { position: "bottom-right", sound: "auto", nowMs: now },
  );
  assert.equal(upgradeNote.sound, "done");
  assert.equal(upgradeNote.position, "bottom-right");
  assert.equal(upgradeNote.title, "Tokenmaxx UPGRADE: codex:team-a 7d (80% left)");

  assert.throws(() => mapAlertToNotification(pushAlert, { position: "middle" }));
  assert.throws(() => mapAlertToNotification(pushAlert, { sound: "klaxon" }));
});

test("runNotifyFlow dispatches notifications on alerts and is a no-op when quiet", async () => {
  const calls = [];
  const snapWithAlerts = sampleSnapshot();

  const activeRes = await runNotifyFlow({
    ccstatBin: "/fake/ccstat",
    herdrBin: "/fake/herdr",
    nowMs: Date.parse("2026-12-11T08:00:00Z"),
    execCommand: async (bin, args) => {
      calls.push({ bin, args });
      if (bin === "/fake/ccstat") {
        return {
          ok: true,
          code: 0,
          stdout: JSON.stringify({
            schema_version: 1,
            alerts: snapWithAlerts.alerts,
            provider_errors: [],
          }),
          stderr: "",
        };
      }
      return { ok: true, code: 0, stdout: "", stderr: "" };
    },
  });

  assert.equal(activeRes.ok, true);
  assert.equal(activeRes.dispatched, 1);
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[0].args, ["quota", "--alerts-only", "--json"]);
  assert.equal(calls[1].bin, "/fake/herdr");
  assert.equal(calls[1].args[0], "notification");
  assert.equal(calls[1].args[1], "show");

  // Quiet run: 0 alerts -> 0 herdr invocations
  const quietCalls = [];
  const quietRes = await runNotifyFlow({
    ccstatBin: "/fake/ccstat",
    herdrBin: "/fake/herdr",
    execCommand: async (bin, args) => {
      quietCalls.push({ bin, args });
      return {
        ok: true,
        code: 0,
        stdout: JSON.stringify({ schema_version: 1, alerts: [], provider_errors: [] }),
        stderr: "",
      };
    },
  });
  assert.equal(quietRes.ok, true);
  assert.equal(quietRes.dispatched, 0);
  assert.equal(quietCalls.length, 1);
});

test("runStatuslineFlow and runSummaryFlow handle fallback and quiet summary", async () => {
  const unavailable = await runStatuslineFlow({
    execCommand: async () => ({ ok: false, code: 127, stdout: "", stderr: "ENOENT" }),
  });
  assert.equal(unavailable, "quota: unavailable");

  const snap = sampleSnapshot();
  const note = mapSnapshotToSummaryNotification(snap);
  assert.equal(note.sound, "none");
  assert.match(note.title, /1 alert\(s\) across 3 windows/);

  const herdrCalls = [];
  const summaryRes = await runSummaryFlow({
    ccstatBin: "/fake/ccstat",
    herdrBin: "/fake/herdr",
    execCommand: async (bin, args) => {
      if (bin === "/fake/ccstat") {
        return { ok: true, code: 0, stdout: JSON.stringify(snap), stderr: "" };
      }
      herdrCalls.push({ bin, args });
      return { ok: true, code: 0, stdout: "", stderr: "" };
    },
  });
  assert.equal(summaryRes.ok, true);
  assert.equal(summaryRes.dispatched, 1);
  assert.equal(herdrCalls.length, 1);
});

test("CLI subprocess executes cleanly against mocked ccstat and herdr binaries", async () => {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "herdr-tokenmaxx-test-"));
  const snapFile = path.join(tmp, "snapshot.json");
  const alertsFile = path.join(tmp, "alerts.json");
  const logFile = path.join(tmp, "herdr-calls.jsonl");
  const fakeCcstat = path.join(tmp, "ccstat");
  const fakeHerdr = path.join(tmp, "herdr");

  const snap = sampleSnapshot();
  fs.writeFileSync(snapFile, JSON.stringify(snap), "utf8");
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
`,
    "utf8",
  );

  fs.chmodSync(fakeCcstat, 0o755);
  fs.chmodSync(fakeHerdr, 0o755);

  const env = {
    ...process.env,
    CCSTAT_BIN: fakeCcstat,
    HERDR_BIN_PATH: fakeHerdr,
    MOCK_SNAP_FILE: snapFile,
    MOCK_ALERTS_FILE: alertsFile,
    MOCK_HERDR_LOG: logFile,
  };

  try {
    const statusRes = await execFileAsync(BIN_PATH, ["statusline"], { env });
    assert.match(statusRes.stdout, /zai 7d 97% left/);

    const dashRes = await execFileAsync(BIN_PATH, ["dashboard", "--once"], { env });
    assert.match(dashRes.stdout, /Tokenmaxx Quota/);
    assert.match(dashRes.stdout, /Push flagship \/ fast mode/);

    const notifyRes = await execFileAsync(BIN_PATH, ["notify"], { env });
    assert.match(notifyRes.stdout, /Dispatched 1 Herdr notification/);

    const recorded = fs
      .readFileSync(logFile, "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l));
    assert.equal(recorded.length, 1);
    assert.equal(recorded[0][0], "notification");
    assert.equal(recorded[0][1], "show");
    assert.equal(recorded[0][2], "Tokenmaxx PUSH!: zai 7d (97% left)");

    // Quiet alerts -> no second line appended to fakeHerdr log
    fs.writeFileSync(
      alertsFile,
      JSON.stringify({ schema_version: 1, alerts: [], provider_errors: [] }),
      "utf8",
    );
    const quietNotify = await execFileAsync(BIN_PATH, ["notify"], { env });
    assert.equal(quietNotify.stdout, "");
    assert.equal(
      fs.readFileSync(logFile, "utf8").trim().split("\n").length,
      1,
    );
  } finally {
    fs.rmSync(tmp, { recursive: true, force: true });
  }
});
