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
  formatPctText,
  formatSidebarPills,
  isEstimateBucket,
  parseQuotaSnapshot,
  shortProviderLabel,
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

test("estimate buckets are labelled /est and unknown percentages render n/a, never 0%", () => {
  const nowMs = Date.parse("2026-12-11T08:00:00Z");
  const raw = {
    schema_version: 1,
    generated_at: "2026-12-11T08:00:00Z",
    stale_after_secs: 60,
    buckets: [
      {
        id: "claude:local:5h",
        provider: "claude",
        account: "default",
        group: "local-est",
        window_label: "5h",
        remaining_pct: 80,
        used_pct: 20,
        plan_type: "est",
        source: "claude_local_5h_block_estimate",
        pacing: { state: "on_track" },
      },
      {
        id: "zai:default:7d",
        provider: "zai",
        account: "default",
        window_label: "7d",
        remaining_pct: null,
        used_pct: null,
        pacing: { state: "on_track" },
      },
    ],
    alerts: [],
    provider_errors: [],
  };

  const snap = parseQuotaSnapshot(raw, nowMs);
  const est = snap.buckets.find((b) => b.id === "claude:local:5h");
  const unknown = snap.buckets.find((b) => b.id === "zai:default:7d");
  assert.equal(est.is_estimate, true);
  assert.equal(shortProviderLabel(est), "claude/est");
  assert.equal(isEstimateBucket({ bucket_id: "claude:local:5h", provider: "claude" }), true);
  assert.equal(isEstimateBucket({ id: "cliproxy:acct:5h", provider: "cliproxy", account: "acct" }), false);

  assert.equal(unknown.remaining_pct, null);
  assert.equal(formatPctText(unknown.remaining_pct), "n/a");
  assert.equal(formatPctText(0), "0%");
  // Known values sort ahead of unknown ones.
  assert.equal(snap.buckets[snap.buckets.length - 1].id, "zai:default:7d");

  const pills = formatSidebarPills(snap, 3, nowMs);
  assert.deepEqual(
    pills.map((p) => `${p.label} ${p.pctText}`),
    ["claude/est 5h 80%", "zai 7d n/a"],
  );
});

test("model-scoped Claude windows are tagged so they differ from the all-models window", () => {
  assert.equal(shortProviderLabel({ provider: "claude", account: "default", window_label: "7d" }), "claude");
  assert.equal(
    shortProviderLabel({ provider: "claude", account: "default", group: "fable", window_label: "7d" }),
    "claude/fable",
  );
  assert.equal(
    shortProviderLabel({ provider: "claude", account: "default", group: "local-est", source: "claude_local_5h_block_estimate" }),
    "claude/est",
  );
});

test("sidebar pills show every account once, naming OMP logins claude A/B and codex", () => {
  const nowMs = Date.parse("2026-12-11T08:00:00Z");
  const b = (account, window_label, remaining_pct, state, group = null) => ({
    id: `omp:${account}:${window_label}${group ? `:${group}` : ""}`,
    provider: "omp",
    account,
    group,
    window_label,
    remaining_pct,
    pacing: { state },
  });
  const snap = parseQuotaSnapshot(
    {
      generated_at: "2026-12-11T08:00:00Z",
      buckets: [
        { id: "antigravity:gemini-5h", provider: "antigravity", account: "default", window_label: "5h", remaining_pct: 86, pacing: { state: "push_hard" } },
        { id: "antigravity:gemini-7d", provider: "antigravity", account: "default", window_label: "7d", remaining_pct: 90, pacing: { state: "push_hard" } },
        b("anthropic-99", "5h", 100, "upgrade_tier"),
        b("anthropic-99", "7d", 0, "exhausted", "fable"),
        b("anthropic-98", "5h", 87, "on_pace"),
        b("anthropic-98", "7d", 98, "on_pace"),
        b("openai-codex-91", "7d", 93, "on_pace"),
      ],
    },
    nowMs,
  );
  assert.deepEqual(
    formatSidebarPills(snap, 8, nowMs).map((p) => `${p.label} ${p.pctText}`),
    ["agy 7d 90%", "claude B/fable 7d 0%", "claude A 7d 98%", "codex 7d 93%"],
  );
  // A lone login of a service gets no letter.
  assert.equal(shortProviderLabel(b("anthropic-98", "5h", 1, "on_pace"), [b("anthropic-98", "5h", 1, "on_pace")]), "claude");
});

test("account_name/account_short beat the A/B letters; null keeps old labels", () => {
  const omp = (account) => ({ provider: "omp", account, window_label: "5h" });
  const peers = [omp("anthropic-98"), omp("anthropic-99")];
  assert.equal(shortProviderLabel(omp("anthropic-98"), peers), "claude A");
  assert.equal(shortProviderLabel({ ...omp("anthropic-98"), account_name: null, account_short: null }, peers), "claude A");
  const named = { ...omp("anthropic-98"), account_name: "Work 1", account_short: "1" };
  assert.equal(shortProviderLabel(named, peers), "claude Work 1");
  assert.equal(shortProviderLabel(named, peers, { compact: true }), "claude 1");
  assert.equal(shortProviderLabel({ ...named, account_short: null }, peers, { compact: true }), "claude Work 1");
  assert.equal(shortProviderLabel({ ...named, group: "fable" }, peers), "claude Work 1/fable");
  // Non-OMP providers keep `provider:account`, or use the name when one is set.
  assert.equal(shortProviderLabel({ provider: "cliproxy", account: "x" }), "cpa:x");
  assert.equal(shortProviderLabel({ provider: "cliproxy", account: "x", account_name: "Hub" }), "cpa:Hub");
});

test("account_order sorts pills ahead of unordered accounts, ties keep current order", () => {
  const mk = (id, order) => ({
    id,
    provider: "omp",
    account: id,
    window_label: "5h",
    remaining_pct: 50,
    account_order: order,
    pacing: { state: "on_pace" },
  });
  const snap = { buckets: [mk("a", null), mk("b", 2), mk("c", 1), mk("d", null), mk("e", 2)] };
  assert.deepEqual(
    formatSidebarPills(snap, 5).map((p) => p.id),
    ["c", "b", "e", "a", "d"],
  );
  const unordered = { buckets: [mk("x", null), mk("y", null)] };
  assert.deepEqual(formatSidebarPills(unordered, 5).map((p) => p.id), ["x", "y"]);
});
