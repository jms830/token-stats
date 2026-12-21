export const DEFAULT_DESKTOP_COOLDOWN_SECS = 1800;

/** Urgency rank aligned with `ccstat_quota::PacingState::urgency_rank`. */
export function stateUrgencyRank(state) {
  switch (state) {
    case "push_hard":
      return 5;
    case "exhausted":
      return 4;
    case "throttle":
      return 3;
    case "upgrade_tier":
      return 2;
    case "on_pace":
      return 1;
    default:
      return 0;
  }
}

/** Compact label for pacing state. */
export function stateShortTag(state) {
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

/** Map pacing state to Herdr theme semantic color key (`working`, `done`, `blocked`, `accent`, `muted`). */
export function stateColorKey(state) {
  switch (state) {
    case "push_hard":
      return "working";
    case "upgrade_tier":
      return "accent";
    case "on_pace":
      return "done";
    case "throttle":
    case "exhausted":
    case "blocked":
      return "blocked";
    default:
      return "muted";
  }
}

/** Human-readable kickoff action label matching `SuggestedAction`. */
export function actionLabel(suggestedAction) {
  switch (suggestedAction) {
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
    default:
      return String(suggestedAction || "Maintain pace");
  }
}

/** Format compact countdown favoring live `resets_at` over static `resets_in_secs`. */
export function formatCountdown(resetsInSecs, resetsAt = null, nowMs = Date.now()) {
  let secs = null;
  if (resetsAt) {
    const targetMs = Date.parse(resetsAt);
    if (Number.isFinite(targetMs)) {
      secs = Math.trunc((targetMs - nowMs) / 1000);
    }
  }
  if (secs === null && typeof resetsInSecs === "number" && Number.isFinite(resetsInSecs)) {
    secs = Math.trunc(resetsInSecs);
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

/**
 * Whether a bucket (or alert) is a local heuristic estimate rather than a real
 * provider quota read, e.g. ccstat's `claude:local:5h` direct-plan block estimate.
 */
export function isEstimateBucket(bucket) {
  if (!bucket) return false;
  return (
    bucket.group === "local-est" ||
    bucket.plan_type === "est" ||
    String(bucket.source || "").endsWith("_estimate") ||
    /:local:/.test(String(bucket.bucket_id || bucket.id || ""))
  );
}

/** Finite 0–100 percentage, or `null` when the value is missing/unknown (never coerced to 0). */
export function clampPctOrNull(value) {
  if (value === null || value === undefined || value === "") return null;
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  return Math.max(0, Math.min(100, n));
}

/** Rounded `NN%` text, or `n/a` when the percentage is unknown. */
export function formatPctText(value) {
  const pct = clampPctOrNull(value);
  return pct === null ? "n/a" : `${Math.round(pct)}%`;
}

// OMP accounts are `<upstream>-<credentialId>` (see the omp provider); name them by service.
const OMP_SERVICE_NAMES = {
  anthropic: "claude",
  "openai-codex": "codex",
  "github-copilot": "copilot",
  "google-antigravity": "agy",
};

/**
 * Upstream service of an OMP account. Contract with the OMP quota provider:
 * accounts are `{upstream}-{suffix}`, where the upstream may contain dashes
 * (`github-copilot`, `openai-codex`) but the suffix never does (a numeric id,
 * an alphanumeric/underscore id, `h` + 8 hex hash, or an ordinal). So the
 * split at the last dash is exact: `github-copilot-3` -> `github-copilot`,
 * `anthropic-h1a2b3c4d` -> `anthropic`.
 */
export function ompService(account) {
  const m = /^(.+)-([^-]+)$/.exec(String(account || ""));
  return m ? m[1] : null;
}

function nativeProviderBase(prov) {
  return prov === "antigravity" ? "agy" : prov === "cliproxy" ? "cpa" : prov;
}

/**
 * Deterministic natural-order compare that does not depend on `Intl` (QuickJS
 * ignores `localeCompare`'s `numeric` option). Digit runs compare by numeric
 * value, then the shorter run first (`1` < `01`); other runs compare with `<`;
 * the exact strings break any remaining tie.
 */
export function naturalCompare(a, b) {
  const sa = String(a);
  const sb = String(b);
  const ra = sa.match(/\d+|\D+/g) || [];
  const rb = sb.match(/\d+|\D+/g) || [];
  const n = Math.min(ra.length, rb.length);
  for (let i = 0; i < n; i++) {
    const x = ra[i];
    const y = rb[i];
    const xNum = /^\d/.test(x);
    const yNum = /^\d/.test(y);
    if (xNum && yNum) {
      // Compare by value without Number(), so long ids keep full precision.
      const xv = x.replace(/^0+(?=\d)/, "");
      const yv = y.replace(/^0+(?=\d)/, "");
      if (xv.length !== yv.length) return xv.length - yv.length;
      if (xv !== yv) return xv < yv ? -1 : 1;
      if (x.length !== y.length) return x.length - y.length;
    } else if (x !== y) {
      return x < y ? -1 : 1;
    }
  }
  if (ra.length !== rb.length) return ra.length - rb.length;
  return sa < sb ? -1 : sa > sb ? 1 : 0;
}

/**
 * Configured/upstream account name (`account_name`), or the compact badge (`account_short`)
 * when `compact` and one is set. `null` when ccstat reported neither.
 */
export function accountLabel(bucket, { compact = false } = {}) {
  const clean = (v) => (typeof v === "string" && v.trim() ? v.trim() : null);
  const name = clean(bucket?.account_name);
  return compact ? (clean(bucket?.account_short) ?? name) : name;
}

/** Stable sort by `account_order` (lower first, unset last); ties keep the current order. */
export function sortByAccountOrder(buckets) {
  const order = (b) => (Number.isFinite(b?.account_order) ? b.account_order : Number.POSITIVE_INFINITY);
  return buckets
    .map((b, i) => [b, i])
    .sort(([a, ai], [b, bi]) => {
      const oa = order(a);
      const ob = order(b);
      return oa === ob ? ai - bi : oa < ob ? -1 : 1;
    })
    .map(([b]) => b);
}

/** Spreadsheet-style account letters: 0 -> A, 25 -> Z, 26 -> AA, 27 -> AB. */
export function accountLetters(index) {
  let n = Math.floor(index) + 1;
  let out = "";
  while (n > 0) {
    const rem = (n - 1) % 26;
    out = String.fromCharCode(65 + rem) + out;
    n = Math.floor((n - 1) / 26);
  }
  return out;
}

/**
 * Short display label for a provider bucket. Pass the snapshot's buckets as `peers`
 * so two unnamed OMP logins of one service read `claude A` / `claude B` (ordered by
 * account), and an OMP login reads `omp:claude` when a native `claude` bucket is also
 * present. A ccstat `account_name` (or `account_short` when `compact`) wins over the letter.
 */
export function shortProviderLabel(bucket, peers = null, { compact = false } = {}) {
  const prov = String(bucket?.provider || "quota");
  const service = prov === "omp" ? ompService(bucket?.account) : null;
  const named = accountLabel(bucket, { compact });
  let base;
  let acct = "";
  if (service) {
    const peerList = Array.isArray(peers) ? peers : [];
    base = OMP_SERVICE_NAMES[service] ?? service;
    if (peerList.some((p) => p?.provider && p.provider !== "omp" && nativeProviderBase(String(p.provider)) === base)) {
      base = `omp:${base}`;
    }
    if (named) {
      acct = ` ${named}`;
    } else {
      const accounts = [
        ...new Set(
          peerList
            .filter((p) => p?.provider === "omp" && ompService(p.account) === service)
            .map((p) => String(p.account)),
        ),
      ].sort(naturalCompare);
      const idx = accounts.indexOf(String(bucket.account));
      if (accounts.length > 1 && idx >= 0) acct = ` ${accountLetters(idx)}`;
    }
  } else {
    base = nativeProviderBase(prov);
    acct = named
      ? `:${named}`
      : bucket?.account && bucket.account !== "default" && bucket.account !== bucket.provider
        ? `:${bucket.account}`
        : "";
  }
  if (isEstimateBucket(bucket)) return `${base}${acct}/est`;
  // Model-scoped Claude windows (e.g. the Fable weekly limit) get their own tag so
  // they don't read as a second copy of the all-models window.
  const scoped = prov === "claude" || service === "anthropic";
  const scope =
    scoped && bucket?.group && bucket.group !== bucket.account
      ? `/${String(bucket.group).split(" · ").pop()}`
      : "";
  return `${base}${acct}${scope}`;
}

/** Parse and normalize a `ccstat quota --json` snapshot with live countdowns and staleness. */
export function parseQuotaSnapshot(rawJson, nowMs = Date.now()) {
  const parsed = typeof rawJson === "string" ? JSON.parse(rawJson) : rawJson;
  if (!parsed || !Array.isArray(parsed.buckets)) {
    throw new Error("Invalid ccstat quota snapshot: missing `buckets` array.");
  }

  const staleAfterSecs = Math.max(5, Number(parsed.stale_after_secs) || 60);
  const generatedMs = Date.parse(parsed.generated_at || "");
  const ageSecs = Number.isFinite(generatedMs)
    ? Math.max(0, (nowMs - generatedMs) / 1000)
    : Number.POSITIVE_INFINITY;
  const isFresh = ageSecs <= staleAfterSecs;
  const isStale = ageSecs > staleAfterSecs * 3;

  const buckets = parsed.buckets
    .map((b) => {
      const targetMs = b?.resets_at ? Date.parse(b.resets_at) : Number.NaN;
      const liveSecs = Number.isFinite(targetMs)
        ? Math.trunc((targetMs - nowMs) / 1000)
        : (typeof b?.resets_in_secs === "number" ? b.resets_in_secs : null);
      return {
        ...b,
        resets_in_secs: liveSecs,
        remaining_pct: clampPctOrNull(b?.remaining_pct),
        used_pct: clampPctOrNull(b?.used_pct),
        is_estimate: isEstimateBucket(b),
      };
    })
    .sort((a, b) => {
      const rankDiff = stateUrgencyRank(b?.pacing?.state) - stateUrgencyRank(a?.pacing?.state);
      if (rankDiff !== 0) return rankDiff;
      // Unknown (n/a) percentages sort after every known value.
      const pctDiff = (b?.remaining_pct ?? -1) - (a?.remaining_pct ?? -1);
      if (pctDiff !== 0) return pctDiff;
      return String(a?.id || "").localeCompare(String(b?.id || ""));
    });

  return {
    schema_version: parsed.schema_version ?? 1,
    generated_at: parsed.generated_at ?? new Date(nowMs).toISOString(),
    stale_after_secs: staleAfterSecs,
    from_cache: Boolean(parsed.from_cache),
    age_secs: ageSecs,
    is_fresh: isFresh,
    is_stale: isStale,
    buckets,
    alerts: Array.isArray(parsed.alerts) ? parsed.alerts : [],
    provider_errors: Array.isArray(parsed.provider_errors) ? parsed.provider_errors : [],
  };
}

/** Classify overall snapshot into headline, Herdr toast level, badge text, and top push targets. */
export function classifySummary(snapshot, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const alerts = Array.isArray(snapshot?.alerts) ? snapshot.alerts : [];
  const pushBuckets = buckets.filter((b) => b?.pacing?.state === "push_hard");
  const upgradeBuckets = buckets.filter((b) => b?.pacing?.state === "upgrade_tier");
  const warningBuckets = buckets.filter((b) =>
    ["throttle", "exhausted"].includes(b?.pacing?.state),
  );

  const top = buckets[0] ?? null;
  const topState = top?.pacing?.state || "unknown";
  const topPct = top ? formatPctText(top.remaining_pct) : "n/a";
  const topReset = top ? formatCountdown(top.resets_in_secs, top.resets_at ?? null, nowMs) : "-";

  let headline = "No quota windows";
  let badge = "EMPTY";
  let level = "info";

  if (pushBuckets.length > 0) {
    const p0 = pushBuckets[0];
    const pReset = formatCountdown(p0.resets_in_secs, p0.resets_at ?? null, nowMs);
    headline = `PUSH! ${shortProviderLabel(p0, buckets)} ${p0.window_label} (${formatPctText(p0.remaining_pct)} · ${pReset})`;
    badge = `PUSH! (${pushBuckets.length})`;
    level = "warning";
  } else if (warningBuckets.length > 0) {
    const w0 = warningBuckets[0];
    headline = `${stateShortTag(w0.pacing.state)} ${shortProviderLabel(w0, buckets)} ${w0.window_label} (${formatPctText(w0.remaining_pct)})`;
    badge = stateShortTag(w0.pacing.state);
    level = "error";
  } else if (upgradeBuckets.length > 0) {
    const u0 = upgradeBuckets[0];
    headline = `UPGRADE ${shortProviderLabel(u0, buckets)} ${u0.window_label} (${formatPctText(u0.remaining_pct)} · ${formatCountdown(u0.resets_in_secs, u0.resets_at ?? null, nowMs)})`;
    badge = "UPGRADE";
    level = "info";
  } else if (top) {
    headline = `Tokenmaxx OK · ${shortProviderLabel(top, buckets)} ${top.window_label} ${topPct} (${topReset})`;
    badge = "OK";
    level = "success";
  }

  return {
    headline,
    badge,
    level,
    urgency: stateUrgencyRank(topState),
    pushBuckets,
    upgradeBuckets,
    warningBuckets,
    topBuckets: buckets.slice(0, 4),
    alertCount: alerts.length,
    isStale: Boolean(snapshot?.is_stale),
  };
}

// Pill priority for one account's representative window: blocking states first.
function pillStateRank(state) {
  switch (state) {
    case "exhausted":
      return 5;
    case "throttle":
      return 4;
    case "push_hard":
      return 3;
    case "upgrade_tier":
      return 2;
    case "on_pace":
      return 1;
    default:
      return 0;
  }
}

const WINDOW_UNIT_MINUTES = { m: 1, h: 60, d: 1440, w: 10080 };

function windowMinutes(bucket) {
  if (typeof bucket?.window_minutes === "number" && Number.isFinite(bucket.window_minutes)) {
    return bucket.window_minutes;
  }
  const m = /^(\d+)([mhdw])$/.exec(String(bucket?.window_label || ""));
  return m ? Number(m[1]) * WINDOW_UNIT_MINUTES[m[2]] : Number.POSITIVE_INFINITY;
}

/**
 * Whether `a` should represent its account's pill over `b`: the more blocking
 * state (exhausted > throttle > push_hard > upgrade_tier > on_pace), then the
 * lowest known remaining percent, then the shorter window.
 */
function isBetterPillBucket(a, b) {
  const rankDiff = pillStateRank(a?.pacing?.state) - pillStateRank(b?.pacing?.state);
  if (rankDiff !== 0) return rankDiff > 0;
  const ap = a?.remaining_pct ?? Number.POSITIVE_INFINITY;
  const bp = b?.remaining_pct ?? Number.POSITIVE_INFINITY;
  if (ap !== bp) return ap < bp;
  return windowMinutes(a) < windowMinutes(b);
}

/**
 * Whether a cached snapshot shows a window whose reset has already passed. ccstat may hold a
 * newer reading of that window (an OMP row that reset while its native twin is current), so
 * a fresh-but-outlived cache should be re-read through `ccstat quota` instead.
 */
export function snapshotOutlivedReset(snapshot, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  return buckets.some((b) => {
    const resetMs = b?.resets_at ? Date.parse(b.resets_at) : Number.NaN;
    return Number.isFinite(resetMs) && resetMs <= nowMs;
  });
}

/**
 * Compact sidebar pills: one per account, so a second window of one account never hides
 * another account. Accounts are ordered by `account_order` (unset last); ties keep the
 * order of their first bucket in `parseQuotaSnapshot` order. Each pill shows that
 * account's most binding window (see `isBetterPillBucket`).
 */
export function formatSidebarPills(snapshot, maxItems = 3, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const byAccount = new Map();
  for (const b of buckets) {
    // One account seen through two providers (native Claude and an OMP login) shares
    // ccstat's `account_key`, so it gets one pill.
    const key = b?.account_key ? `key|${b.account_key}` : `${b?.provider}|${b?.account ?? ""}`;
    const current = byAccount.get(key);
    if (!current || isBetterPillBucket(b, current)) byAccount.set(key, b);
  }
  const perAccount = [...byAccount.values()];
  return sortByAccountOrder(perAccount).slice(0, Math.max(1, maxItems)).map((b) => {
    const state = b?.pacing?.state || "unknown";
    const known = clampPctOrNull(b?.remaining_pct);
    const pct = known === null ? null : Math.round(known);
    return {
      id: b?.id || `${b?.provider}-${b?.window_label}`,
      label: `${shortProviderLabel(b, buckets, { compact: true })} ${b?.window_label || ""}`.trim(),
      pct,
      pctText: formatPctText(known),
      resetText: formatCountdown(b?.resets_in_secs, b?.resets_at ?? null, nowMs),
      state,
      tag: stateShortTag(state),
      colorKey: stateColorKey(state),
    };
  });
}

/** Build a ready-to-paste token-maxxing kickoff prompt from surplus quota buckets. */
export function buildKickoffPrompt(snapshot, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const targets = buckets.filter((b) =>
    ["push_hard", "upgrade_tier"].includes(b?.pacing?.state),
  );
  const chosen = targets.length > 0 ? targets : buckets.slice(0, 2);

  if (chosen.length === 0) {
    return "Check `ccstat quota --json` and review remaining subscription capacity before starting a flagship session.";
  }

  const lines = chosen.slice(0, 3).map((b) => {
    const pct = formatPctText(b.remaining_pct);
    const reset = formatCountdown(b.resets_in_secs, b.resets_at ?? null, nowMs);
    const surplus =
      typeof b.pacing?.surplus_pct === "number"
        ? ` (+${Math.round(b.pacing.surplus_pct)}% surplus)`
        : "";
    return `- ${b.provider} (${b.account}/${b.window_label}${isEstimateBucket(b) ? ", estimate" : ""}): ${pct} left, resets in ${reset}${surplus} — ${actionLabel(b.pacing?.suggested_action)}`;
  });

  return [
    "Tokenmaxx window active — prioritize high-value work on our highest-headroom provider/tier before quota resets:",
    ...lines,
    "Switch to flagship / fast mode (highest reasoning effort or parallel delegates) for approved backlog items.",
  ].join("\n");
}

function normalizeStateMap(prevState) {
  if (!prevState || typeof prevState !== "object" || typeof prevState.buckets !== "object") {
    return { schema_version: 1, buckets: {} };
  }
  return { schema_version: 1, buckets: { ...prevState.buckets } };
}

/**
 * Decide which alert outputs one card delivers. Toasts (and the cooldown state
 * they consume) belong to the toast owner, or to any card when forced; the
 * dock badge follows `dockBadge` alone, whoever owns the toasts.
 */
export function alertDeliveryPlan({ toastOwner = false, dockBadge = false, force = false } = {}) {
  const toast = toastOwner === true || force === true;
  const badge = dockBadge === true;
  return { evaluate: toast || badge, toast, badge };
}

/**
 * Resolve where ccstat runs from a `{ machine, ccstatBin }` source (layout
 * props, or the target a sidebar shares for palette dialogs).
 *
 * `machine` must be a non-empty string (a Herdr machine name) or null/absent
 * (local). Anything else is a config error: Herdr would ignore an invalid `on`
 * and run locally, so the data would be mislabelled as the remote machine's.
 */
export function resolveQuotaTarget(source) {
  const src = source && typeof source === "object" ? source : {};
  const ccstatBin =
    typeof src.ccstatBin === "string" && src.ccstatBin.trim() !== "" ? src.ccstatBin : "ccstat";
  const raw = src.machine;
  if (raw === undefined || raw === null) {
    return { machine: null, ccstatBin, error: null };
  }
  if (typeof raw === "string" && raw.trim() !== "") {
    return { machine: raw, ccstatBin, error: null };
  }
  return {
    machine: null,
    ccstatBin,
    error: `Invalid "machine" prop (${JSON.stringify(raw) ?? String(raw)}): use a machine name from \`hc machine ls\`, or null / remove it to run locally.`,
  };
}

/** Where a view's numbers come from, shown in the dialog header and remote toasts. */
export function targetLabel(target) {
  return target?.machine ? `on ${target.machine}` : "local";
}

/** Prefix a toast with its machine when the reporting card reads a remote one. */
export function labelToastForTarget(toast, target) {
  if (!toast || !target?.machine) return toast;
  return { ...toast, title: `[${target.machine}] ${toast.title ?? ""}`.trimEnd() };
}

/** How long a sidebar's shared target stays valid without a re-stamp (3 refresh ticks). */
export const SHARED_TARGET_MAX_AGE_MS = 90_000;

/**
 * Pick the props a dialog resolves its target from. A dialog whose own props
 * name a `machine` or `ccstatBin` (an overlay, or a card's details view) uses
 * them. A palette dialog has neither, so it uses the target a mounted sidebar
 * shares, but only while that sidebar keeps re-stamping it; a stale entry, from
 * a sidebar that was removed or from a previous app session, falls back to local.
 */
export function dialogTargetSource(ownProps, sharedTarget, nowMs, maxAgeMs = SHARED_TARGET_MAX_AGE_MS) {
  const own = ownProps && typeof ownProps === "object" ? ownProps : {};
  if ("machine" in own || "ccstatBin" in own) {
    return own;
  }
  const seenAt = sharedTarget?.seenAt;
  if (typeof seenAt === "number" && Number.isFinite(seenAt) && nowMs - seenAt >= 0 && nowMs - seenAt <= maxAgeMs) {
    return sharedTarget;
  }
  return {};
}

/** Evaluate independent Herdr Desktop toast/sound/badge alert delivery with 30m cooldown. */
export function evaluateDesktopAlerts(
  snapshot,
  prevState,
  { cooldownSecs = DEFAULT_DESKTOP_COOLDOWN_SECS, nowMs = Date.now(), force = false } = {},
) {
  const nextState = normalizeStateMap(prevState);
  const candidateAlerts = Array.isArray(snapshot?.alerts) ? snapshot.alerts : [];
  const summary = classifySummary(snapshot, nowMs);

  const dockBadge =
    summary.pushBuckets.length > 0
      ? "MAX"
      : summary.warningBuckets.length > 0
        ? "!"
        : null;

  const newAlerts = [];
  for (const alert of candidateAlerts) {
    const key = alert?.bucket_id || alert?.alert_id;
    if (!key) continue;
    const prev = nextState.buckets[key];

    let shouldFire = false;
    if (force || !prev) {
      shouldFire = true;
    } else if (stateUrgencyRank(alert.state) > stateUrgencyRank(prev.state)) {
      shouldFire = true;
    } else {
      const prevResetMs = prev.resets_at ? Date.parse(prev.resets_at) : Number.NaN;
      const nextResetMs = alert.resets_at ? Date.parse(alert.resets_at) : Number.NaN;
      if (
        Number.isFinite(nextResetMs) &&
        (!Number.isFinite(prevResetMs) || Math.abs(nextResetMs - prevResetMs) > 60_000)
      ) {
        shouldFire = true;
      } else {
        const prevAtMs = prev.alerted_at ? Date.parse(prev.alerted_at) : Number.NaN;
        if (!Number.isFinite(prevAtMs) || (nowMs - prevAtMs) / 1000 >= cooldownSecs) {
          shouldFire = true;
        }
      }
    }

    if (shouldFire) {
      newAlerts.push(alert);
    }
  }

  newAlerts.sort((a, b) => stateUrgencyRank(b?.state) - stateUrgencyRank(a?.state));

  if (newAlerts.length === 0) {
    return {
      nextState,
      newAlerts: [],
      toast: null,
      sound: null,
      dockBadge,
    };
  }

  const emittedIso = new Date(nowMs).toISOString();
  for (const alert of newAlerts) {
    const key = alert?.bucket_id || alert?.alert_id;
    if (key) {
      nextState.buckets[key] = {
        state: alert.state,
        resets_at: alert.resets_at ?? null,
        alerted_at: emittedIso,
      };
    }
  }

  const top = newAlerts[0];
  const level =
    top.state === "push_hard"
      ? "warning"
      : top.state === "upgrade_tier"
        ? "info"
        : "error";
  const timeout = level === "warning" || level === "error" ? 8000 : 5000;
  const sound =
    top.state === "push_hard" || top.state === "upgrade_tier" ? "done" : "blocked";

  const title =
    newAlerts.length === 1
      ? `Tokenmaxx ${stateShortTag(top.state)}: ${shortProviderLabel(top, snapshot?.buckets)} ${top.window_label} (${formatPctText(top.remaining_pct)} left)`
      : `Tokenmaxx ${stateShortTag(top.state)}: ${newAlerts.length} quota alerts ready`;

  const body =
    newAlerts.length === 1
      ? `${actionLabel(top.suggested_action)} — ${top.detail}`
      : newAlerts
          .slice(0, 3)
          .map(
            (a) =>
              `${stateShortTag(a.state)} ${shortProviderLabel(a, snapshot?.buckets)} ${a.window_label} (${formatPctText(a.remaining_pct)})`,
          )
          .join(" · ");

  return {
    nextState,
    newAlerts,
    toast: {
      title,
      body,
      level,
      timeout,
      action: { name: "mod.open", args: { name: "tokenmaxx" } },
    },
    sound,
    dockBadge,
  };
}
