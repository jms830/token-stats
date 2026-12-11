import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import {
  buildKickoffPrompt,
  classifySummary,
  evaluateDesktopAlerts,
  formatCountdown,
  formatSidebarPills,
  parseQuotaSnapshot,
  stateColorKey,
} from "../quota-logic.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const MOD_ROOT = path.resolve(__dirname, "..");

function sampleRawSnapshot(generatedAt = "2026-12-11T08:00:00Z") {
  return {
    schema_version: 1,
    generated_at: generatedAt,
    stale_after_secs: 60,
    from_cache: true,
    buckets: [
      {
        id: "antigravity:gemini-5h",
        provider: "antigravity",
        account: "default",
        group: "Gemini Models",
        window_label: "5h",
        window_minutes: 300,
        used_pct: 20,
        remaining_pct: 80,
        resets_at: "2026-12-11T10:30:00Z",
        resets_in_secs: 9000,
        plan_type: "pro",
        pacing: {
          state: "on_pace",
          recommendation: "antigravity on pace",
          suggested_action: "maintain",
        },
      },
      {
        id: "codex:default:5h",
        provider: "codex",
        account: "default",
        group: null,
        window_label: "5h",
        window_minutes: 300,
        used_pct: 12,
        remaining_pct: 88,
        resets_at: "2026-12-11T08:42:00Z",
        resets_in_secs: 2520,
        plan_type: "pro",
        pacing: {
          surplus_pct: 74,
          state: "push_hard",
          recommendation: "codex 5h has 88% left before reset in 42m; push flagship/fast",
          suggested_action: "push_flagship_fast",
        },
      },
    ],
    alerts: [
      {
        alert_id: "codex:default:5h:push_hard",
        bucket_id: "codex:default:5h",
        provider: "codex",
        account: "default",
        window_label: "5h",
        state: "push_hard",
        suggested_action: "push_flagship_fast",
        headline: "[PUSH!] codex 5h (88% left, resets in 42m)",
        detail: "codex 5h has 88% left before reset in 42m; push flagship/fast",
        remaining_pct: 88,
        resets_at: "2026-12-11T08:42:00Z",
        emitted_at: generatedAt,
      },
    ],
    provider_errors: [],
  };
}

test("mod.json and install script structure are valid", () => {
  const modJson = JSON.parse(fs.readFileSync(path.join(MOD_ROOT, "mod.json"), "utf8"));
  assert.equal(modJson.place, "none");
  assert.equal(modJson.overlay.kind, "dialog");
  assert.ok(Array.isArray(modJson.palette));
  assert.ok(modJson.palette.some((p) => p.command === "mod.open"));
  assert.ok(modJson.palette.some((p) => p.command === "tokenmaxx.refresh"));

  const installStat = fs.statSync(path.join(MOD_ROOT, "install.sh"));
  assert.notEqual(installStat.mode & 0o111, 0, "install.sh must be executable");
});

test("parseQuotaSnapshot sorts by urgency, tracks staleness, and recalculates reset seconds", () => {
  const nowMs = Date.parse("2026-12-11T08:02:00Z");
  const snap = parseQuotaSnapshot(JSON.stringify(sampleRawSnapshot("2026-12-11T08:00:00Z")), nowMs);
  assert.equal(snap.is_fresh, false); // 120s > 60s
  assert.equal(snap.is_stale, false); // 120s <= 180s
  assert.equal(snap.buckets[0].id, "codex:default:5h");
  assert.equal(snap.buckets[0].resets_in_secs, 40 * 60); // recalculated against nowMs
  assert.equal(formatCountdown(999, "2026-12-11T08:42:00Z", nowMs), "40m");

  const veryOld = parseQuotaSnapshot(sampleRawSnapshot("2026-12-11T07:50:00Z"), nowMs);
  assert.equal(veryOld.is_stale, true);
});

test("classifySummary, formatSidebarPills, and buildKickoffPrompt prioritize surplus buckets", () => {
  const nowMs = Date.parse("2026-12-11T08:00:00Z");
  const snap = parseQuotaSnapshot(sampleRawSnapshot(), nowMs);
  const summary = classifySummary(snap, nowMs);
  assert.equal(summary.level, "warning");
  assert.equal(summary.badge, "PUSH! (1)");
  assert.match(summary.headline, /^PUSH! codex 5h \(88% · 42m\)$/);

  const pills = formatSidebarPills(snap, 2, nowMs);
  assert.equal(pills.length, 2);
  assert.equal(pills[0].label, "codex 5h");
  assert.equal(pills[0].colorKey, "working");
  assert.equal(stateColorKey("exhausted"), "blocked");

  const prompt = buildKickoffPrompt(snap, nowMs);
  assert.match(prompt, /Tokenmaxx window active/);
  assert.match(prompt, /codex \(default\/5h\): 88% left, resets in 42m/);
});

test("evaluateDesktopAlerts handles cooldown, escalation, reset rollover, and dock badge", () => {
  const t0 = Date.parse("2026-12-11T08:00:00Z");
  const snap = parseQuotaSnapshot(sampleRawSnapshot(), t0);

  // First evaluation fires toast opening mod overlay
  const r1 = evaluateDesktopAlerts(snap, null, { nowMs: t0 });
  assert.equal(r1.newAlerts.length, 1);
  assert.equal(r1.toast.level, "warning");
  assert.equal(r1.toast.timeout, 8000);
  assert.deepEqual(r1.toast.action, { name: "mod.open", args: { name: "tokenmaxx" } });
  assert.equal(r1.sound, "done");
  assert.equal(r1.dockBadge, "MAX");

  // Inside cooldown -> suppressed toast, dockBadge persists
  const r2 = evaluateDesktopAlerts(snap, r1.nextState, { nowMs: t0 + 300_000 });
  assert.equal(r2.newAlerts.length, 0);
  assert.equal(r2.toast, null);
  assert.equal(r2.dockBadge, "MAX");

  // Escalate from upgrade_tier -> push_hard bypasses cooldown
  const upgradedFirst = {
    ...snap,
    alerts: [{ ...snap.alerts[0], state: "upgrade_tier", suggested_action: "upgrade_tier" }],
  };
  const baseUp = evaluateDesktopAlerts(upgradedFirst, null, { nowMs: t0 });
  const rEscalated = evaluateDesktopAlerts(snap, baseUp.nextState, { nowMs: t0 + 60_000 });
  assert.equal(rEscalated.newAlerts.length, 1);

  // Reset rollover bypasses cooldown
  const rolledSnap = {
    ...snap,
    alerts: [{ ...snap.alerts[0], resets_at: "2026-12-11T13:42:00Z" }],
  };
  const rRolled = evaluateDesktopAlerts(rolledSnap, r1.nextState, { nowMs: t0 + 120_000 });
  assert.equal(rRolled.newAlerts.length, 1);
});
