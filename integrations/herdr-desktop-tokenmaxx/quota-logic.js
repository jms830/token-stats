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

/** Short display label for a provider bucket. */
export function shortProviderLabel(bucket) {
  const prov = String(bucket?.provider || "quota");
  const base =
    prov === "antigravity"
      ? "agy"
      : prov === "cliproxy"
        ? "cpa"
        : prov;
  const acct =
    bucket?.account &&
    bucket.account !== "default" &&
    bucket.account !== bucket.provider
      ? `:${bucket.account}`
      : "";
  if (isEstimateBucket(bucket)) return `${base}${acct}/est`;
  // Model-scoped Claude windows (e.g. the Fable weekly limit) get their own tag so
  // they don't read as a second copy of the all-models window.
  const scope =
    prov === "claude" && bucket?.group && bucket.group !== bucket.account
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
    headline = `PUSH! ${shortProviderLabel(p0)} ${p0.window_label} (${formatPctText(p0.remaining_pct)} · ${pReset})`;
    badge = `PUSH! (${pushBuckets.length})`;
    level = "warning";
  } else if (warningBuckets.length > 0) {
    const w0 = warningBuckets[0];
    headline = `${stateShortTag(w0.pacing.state)} ${shortProviderLabel(w0)} ${w0.window_label} (${formatPctText(w0.remaining_pct)})`;
    badge = stateShortTag(w0.pacing.state);
    level = "error";
  } else if (upgradeBuckets.length > 0) {
    const u0 = upgradeBuckets[0];
    headline = `UPGRADE ${shortProviderLabel(u0)} ${u0.window_label} (${formatPctText(u0.remaining_pct)} · ${formatCountdown(u0.resets_in_secs, u0.resets_at ?? null, nowMs)})`;
    badge = "UPGRADE";
    level = "info";
  } else if (top) {
    headline = `Tokenmaxx OK · ${shortProviderLabel(top)} ${top.window_label} ${topPct} (${topReset})`;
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

/** Format compact provider pills for sidebar display. */
export function formatSidebarPills(snapshot, maxItems = 3, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  return buckets.slice(0, Math.max(1, maxItems)).map((b) => {
    const state = b?.pacing?.state || "unknown";
    const known = clampPctOrNull(b?.remaining_pct);
    const pct = known === null ? null : Math.round(known);
    return {
      id: b?.id || `${b?.provider}-${b?.window_label}`,
      label: `${shortProviderLabel(b)} ${b?.window_label || ""}`.trim(),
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
      ? `Tokenmaxx ${stateShortTag(top.state)}: ${shortProviderLabel(top)} ${top.window_label} (${formatPctText(top.remaining_pct)} left)`
      : `Tokenmaxx ${stateShortTag(top.state)}: ${newAlerts.length} quota alerts ready`;

  const body =
    newAlerts.length === 1
      ? `${actionLabel(top.suggested_action)} — ${top.detail}`
      : newAlerts
          .slice(0, 3)
          .map(
            (a) =>
              `${stateShortTag(a.state)} ${shortProviderLabel(a)} ${a.window_label} (${formatPctText(a.remaining_pct)})`,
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
