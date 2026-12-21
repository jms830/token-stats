// The quota dialog's model: logins in a fixed order, model caps, verdicts, reset times.
// Wall-clock formatting is local time; pin it so the expected strings hold anywhere.
process.env.TZ = "UTC";

import assert from "node:assert/strict";
import test from "node:test";

import {
  buildVerdicts,
  describeNoData,
  formatDataAge,
  formatResetClock,
  formatResetText,
  groupQuotaByLogin,
  paceTickPct,
  parseQuotaSnapshot,
  windowName,
} from "../quota-logic.js";

const NOW = "2026-12-20T20:08:12Z";
const NOW_MS = Date.parse(NOW);

const omp = (account, key, name, short, order, window_label, remaining_pct, state, extra = {}) => ({
  id: `omp:${account}:${window_label}${extra.group ? `:${extra.group}` : ""}`,
  provider: "omp",
  account,
  account_key: key,
  account_name: name,
  account_short: short,
  account_order: order,
  group: null,
  window_label,
  window_minutes: window_label === "5h" ? 300 : 10_080,
  remaining_pct,
  plan_type: "Team 5x",
  pacing: { state },
  ...extra,
});
const work1 = (...a) => omp("anthropic-98", "org:0000000000a1", "Work 1", "1", 1, ...a);
const work2 = (...a) => omp("anthropic-99", "org:0000000000b2", "Work 2", "2", 2, ...a);
const agy = (id, group, window_label, remaining_pct, state, resets_at) => ({
  id: `antigravity:${id}`,
  provider: "antigravity",
  account: "default",
  group,
  window_label,
  window_minutes: window_label === "5h" ? 300 : 10_080,
  remaining_pct,
  ...(resets_at ? { resets_at } : {}),
  pacing: { state },
});

// The 12 buckets ccstat reported on 2026-12-20 (two Claude Team logins with Fable caps,
// Codex, Antigravity's two pools, Copilot's monthly premium requests).
function realisticBuckets() {
  return [
    agy("3p-5h", "Claude and GPT models", "5h", 100, "unknown"),
    agy("gemini-5h", "Gemini Models", "5h", 89.75, "upgrade_tier", "2026-12-20T22:41:30Z"),
    agy("3p-weekly", "Claude and GPT models", "7d", 100, "unknown"),
    agy("gemini-weekly", "Gemini Models", "7d", 81.19, "on_pace", "2026-12-25T15:52:41Z"),
    work1("5h", 40, "push_hard", { resets_at: "2026-12-20T20:20:00Z", pacing: { state: "push_hard", time_remaining_pct: 3.93 } }),
    work1("7d", 73, "on_pace", { resets_at: "2026-12-27T08:00:00Z" }),
    work1("7d", 75, "on_pace", { group: "fable", resets_at: "2026-12-27T08:00:00Z" }),
    work2("5h", 100, "on_pace", { resets_at: "2026-12-21T00:40:00Z" }),
    work2("7d", 13, "on_pace", { resets_at: "2026-12-22T08:00:00Z" }),
    work2("7d", 0, "exhausted", { group: "fable", resets_at: "2026-12-22T08:00:00Z" }),
    {
      id: "omp:github-copilot-48:copilot:premium",
      provider: "omp",
      account: "github-copilot-48",
      window_label: "Monthly",
      remaining_pct: 98.53,
      plan_type: "individual",
      resets_at: "2027-01-01T00:00:00Z",
      pacing: { state: "unknown" },
    },
    {
      id: "omp:openai-codex-91:primary",
      provider: "omp",
      account: "openai-codex-91",
      account_key: "org:0000000000c3",
      account_name: "self_serve_business_prolite",
      window_label: "7d",
      window_minutes: 10_080,
      remaining_pct: 62,
      plan_type: "self_serve_business_prolite",
      resets_at: "2026-12-26T21:50:23Z",
      pacing: { state: "on_pace" },
    },
  ];
}

const snapshotOf = (buckets) =>
  parseQuotaSnapshot({ generated_at: NOW, from_cache: true, buckets, alerts: [] }, NOW_MS);

const outline = (snapshot) =>
  groupQuotaByLogin(snapshot).logins.map((login) => ({
    title: login.title,
    plan: login.plan,
    rows: login.rows.map((r) =>
      [r.label, r.pool, ...r.caps.map((c) => `cap:${c.model}`)].filter(Boolean).join(" "),
    ),
  }));

test("logins come in a fixed order with model caps under their login window", () => {
  assert.deepEqual(outline(snapshotOf(realisticBuckets())), [
    { title: "Claude Work 1", plan: "Team 5x", rows: ["5 hours", "Week cap:Fable"] },
    { title: "Claude Work 2", plan: "Team 5x", rows: ["5 hours", "Week cap:Fable"] },
    // A lone login's upstream org/plan id is not a name.
    { title: "Codex", plan: null, rows: ["Week"] },
    { title: "Antigravity", plan: null, rows: ["5 hours Gemini", "Week Gemini"] },
    { title: "Copilot", plan: "individual", rows: ["Month"] },
  ]);
});

test("the order never depends on the numbers", () => {
  const flipped = realisticBuckets()
    .reverse()
    .map((b) => ({ ...b, remaining_pct: 100 - b.remaining_pct, pacing: { state: "exhausted" } }));
  assert.deepEqual(
    outline(snapshotOf(flipped)).map((l) => l.title),
    ["Claude Work 1", "Claude Work 2", "Codex", "Antigravity", "Copilot"],
  );
});

test("windows without reset data collapse into one line", () => {
  const { noData } = groupQuotaByLogin(snapshotOf(realisticBuckets()));
  assert.equal(
    describeNoData(noData),
    "2 windows without reset data: Antigravity Claude and GPT (5 hours, Week)",
  );
  assert.equal(describeNoData([]), null);
});

test("verdicts come from ccstat's pacing state and name the login and window", () => {
  const verdicts = buildVerdicts(snapshotOf(realisticBuckets()), NOW_MS);
  assert.deepEqual(verdicts.useNow, [
    {
      id: "omp:anthropic-98:5h",
      state: "push_hard",
      title: "Claude Work 1 · 5 hours",
      detail: "40% left · resets 20:20 (11m)",
    },
    {
      id: "antigravity:gemini-5h",
      state: "upgrade_tier",
      title: "Antigravity Gemini · 5 hours",
      detail: "90% left · resets 22:41 (2h 33m)",
    },
  ]);
  assert.deepEqual(verdicts.easeOff, []);
  // An empty Fable cap is not an empty login.
  assert.deepEqual(verdicts.modelCap, [
    {
      id: "omp:anthropic-99:7d:fable",
      state: "exhausted",
      title: "Fable on Work 2",
      detail: "until Tue 08:00 (1d 11h) · other models fine",
    },
  ]);
});

test("an empty or throttled login window is an ease-off verdict; its empty cap stays a cap", () => {
  const buckets = realisticBuckets().map((b) => {
    if (b.id === "omp:anthropic-99:7d") return { ...b, remaining_pct: 0, pacing: { state: "exhausted" } };
    if (b.id === "omp:openai-codex-91:primary") return { ...b, pacing: { state: "throttle" } };
    return b;
  });
  const verdicts = buildVerdicts(snapshotOf(buckets), NOW_MS);
  assert.deepEqual(
    verdicts.easeOff.map((v) => `${v.title}: ${v.detail}`),
    [
      "Claude Work 2 · Week: empty · back Tue 08:00 (1d 11h)",
      "Codex · Week: burning fast · 62% left · resets Sat 21:50 (6d 1h)",
    ],
  );
  assert.deepEqual(
    verdicts.modelCap.map((v) => v.detail),
    ["until Tue 08:00 (1d 11h)"],
  );
});

test("Claude groups: `<group> · <model>` is a cap of `<group>`; estimates and pools are not caps", () => {
  const claude = (id, group, extra = {}) => ({
    id: `claude:home:${id}`,
    provider: "claude",
    account: "home",
    group,
    window_label: "7d",
    window_minutes: 10_080,
    remaining_pct: 50,
    resets_at: "2026-12-22T08:00:00Z",
    pacing: { state: "on_pace" },
    ...extra,
  });
  const snapshot = snapshotOf([
    claude("7d", "Home"),
    claude("7d-opus", "Home · opus"),
    claude("local:5h", "local-est", { window_label: "5h", window_minutes: 300, source: "claude_local_5h_block_estimate" }),
  ]);
  assert.deepEqual(outline(snapshot), [
    { title: "Claude home", plan: null, rows: ["5 hours estimate", "Week Home cap:Opus"] },
  ]);
});

test("reset times read as a clock today, a weekday this week, else a date", () => {
  assert.equal(formatResetClock(null, "2026-12-20T21:37:00Z", NOW_MS), "21:37");
  assert.equal(formatResetClock(null, "2026-12-22T09:14:00Z", NOW_MS), "Tue 09:14");
  assert.equal(formatResetClock(null, "2027-01-01T00:00:00Z", NOW_MS), "Jan 1");
  assert.equal(formatResetClock(5_340, null, NOW_MS), "21:37");
  assert.equal(formatResetClock(null, null, NOW_MS), null);
  assert.equal(formatResetText({ resets_at: "2026-12-20T21:37:00Z" }, NOW_MS), "21:37 (1h 28m)");
  assert.equal(formatResetText({ resets_at: "2026-12-20T20:08:42Z" }, NOW_MS), "20:08 (<1m)");
  assert.equal(formatResetText({ resets_at: null }, NOW_MS), "no reset");
});

test("window names and the even-pace tick", () => {
  assert.deepEqual(
    [{ window_label: "5h", window_minutes: 300 }, { window_label: "7d" }, { window_label: "Monthly" }, { window_label: "spend-cap" }].map(windowName),
    ["5 hours", "Week", "Month", "spend-cap"],
  );
  // ccstat's own time-left share wins; otherwise it follows from the reset and the window length.
  assert.equal(paceTickPct({ pacing: { time_remaining_pct: 21.3 } }, NOW_MS), 21.3);
  assert.equal(
    paceTickPct({ window_minutes: 300, resets_at: "2026-12-20T21:23:12Z", pacing: {} }, NOW_MS),
    25,
  );
  assert.equal(paceTickPct({ window_label: "Monthly", pacing: {} }, NOW_MS), null);
});

test("data age says live for a fresh uncached read, else how old it is", () => {
  assert.equal(formatDataAge({ generated_at: NOW, from_cache: false }, NOW_MS + 10_000), "live");
  assert.equal(formatDataAge({ generated_at: NOW, from_cache: true }, NOW_MS + 10_000), "updated just now");
  assert.equal(formatDataAge({ generated_at: NOW, from_cache: true }, NOW_MS + 150_000), "updated 2 min ago");
  assert.equal(formatDataAge(null, NOW_MS), "");
});
