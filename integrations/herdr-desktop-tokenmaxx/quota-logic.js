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

/**
 * Map ccstat's own pacing state to a Herdr theme color key: surplus (push/upgrade) is `ansi2`
 * green (Herdr's `done` is blue in some themes), on pace `accent`, throttle `working` amber,
 * exhausted `blocked` red, else `muted`.
 */
export function stateColorKey(state) {
  switch (state) {
    case "push_hard":
    case "upgrade_tier":
      return "ansi2";
    case "on_pace":
      return "accent";
    case "throttle":
      return "working";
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
  if (secs < 60) {
    return "<1m";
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

function ompService(account) {
  const m = /^(.+)-([^-]+)$/.exec(String(account || ""));
  return m ? m[1] : null;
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

/**
 * Short display label for a provider bucket. Pass the snapshot's buckets as `peers`
 * so two OMP logins of one service read `claude A` / `claude B` (ordered by account),
 * or by their ccstat `account_name` (`account_short` when `compact`) when set. A lone
 * login of a service is just the service: its default name is the upstream org, which
 * says nothing there (Codex reports a plan id such as `self_serve_business_prolite`).
 */
export function shortProviderLabel(bucket, peers = null, { compact = false } = {}) {
  const prov = String(bucket?.provider || "quota");
  const service = prov === "omp" ? ompService(bucket?.account) : null;
  const named = accountLabel(bucket, { compact });
  let base;
  let acct = "";
  if (service) {
    base = OMP_SERVICE_NAMES[service] ?? service;
    const accounts = [
      ...new Set(
        (Array.isArray(peers) ? peers : [])
          .filter((p) => p?.provider === "omp" && ompService(p.account) === service)
          .map((p) => String(p.account)),
      ),
    ].sort((a, b) => a.localeCompare(b, undefined, { numeric: true }));
    const several = accounts.length > 1 || !Array.isArray(peers);
    if (named && several) {
      acct = ` ${named}`;
    } else {
      const idx = accounts.indexOf(String(bucket.account));
      if (accounts.length > 1 && idx >= 0 && idx < 26) acct = ` ${String.fromCharCode(65 + idx)}`;
    }
  } else {
    base = prov === "antigravity" ? "agy" : prov === "cliproxy" ? "cpa" : prov;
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

// ── Dialog model: logins in a fixed order, their windows, model caps, verdicts ──

const FAMILY_ALIASES = {
  anthropic: "claude",
  "openai-codex": "codex",
  "google-antigravity": "antigravity",
  "github-copilot": "copilot",
};
const FAMILY_ORDER = ["claude", "codex", "antigravity", "copilot"];
const FAMILY_TITLES = {
  claude: "Claude",
  codex: "Codex",
  antigravity: "Antigravity",
  copilot: "Copilot",
  cliproxy: "CLIProxy",
  zai: "Z.ai",
};
const LABEL_MINUTES = { daily: 1_440, weekly: 10_080, monthly: 43_200 };
const DAY_NAMES = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const MONTH_NAMES = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/** The service a bucket's login belongs to (`claude`, `codex`, ...), through OMP's `<upstream>-<id>` accounts. */
export function serviceFamily(bucket) {
  const prov = String(bucket?.provider || "quota");
  const service = prov === "omp" ? (ompService(bucket?.account) ?? prov) : prov;
  return FAMILY_ALIASES[service] ?? service;
}

function familyTitle(family) {
  return FAMILY_TITLES[family] ?? `${family.charAt(0).toUpperCase()}${family.slice(1)}`;
}

function windowMinutes(bucket) {
  if (Number.isFinite(bucket?.window_minutes) && bucket.window_minutes > 0) return bucket.window_minutes;
  const label = String(bucket?.window_label || "").trim().toLowerCase();
  const m = /^(\d+)\s*([hd])$/.exec(label);
  if (m) return Number(m[1]) * (m[2] === "h" ? 60 : 1_440);
  return LABEL_MINUTES[label] ?? null;
}

/** Plain-words window name: `5 hours`, `Day`, `Week`, `Month`, else ccstat's label. */
export function windowName(bucket) {
  const minutes = windowMinutes(bucket);
  if (minutes === null) return String(bucket?.window_label || "Window");
  if (minutes === 1_440) return "Day";
  if (minutes === 10_080) return "Week";
  if (minutes >= 40_320 && minutes <= 44_640) return "Month";
  if (minutes < 1_440 && minutes % 60 === 0) return minutes === 60 ? "1 hour" : `${minutes / 60} hours`;
  if (minutes % 1_440 === 0) return `${minutes / 1_440} days`;
  return String(bucket?.window_label || "Window");
}

function capitalize(text) {
  return text ? `${text.charAt(0).toUpperCase()}${text.slice(1)}` : text;
}

/**
 * The model a cap bucket limits, or `null` when `bucket` is not a model cap of `parent`.
 * ccstat tags a model-scoped window by its `group`: the model alone when the login window
 * has no group (`fable` under the all-models 7d), else `<login group> · <model>`.
 */
function capModelOf(bucket, parent) {
  const group = bucket?.group;
  if (!group || isEstimateBucket(bucket) || bucket === parent) return null;
  if (parent) {
    if (parent.window_label !== bucket.window_label || isEstimateBucket(parent)) return null;
    if (!parent.group) return capitalize(String(group).split(" · ").pop());
    const prefix = `${parent.group} · `;
    return String(group).startsWith(prefix) ? capitalize(String(group).slice(prefix.length)) : null;
  }
  // OMP only sets `group` for a tier-scoped (per-model) window, even without its login window.
  return bucket.provider === "omp" ? capitalize(String(group)) : null;
}

/** A window ccstat could not pace and cannot say when it resets: nothing to act on. */
function lacksResetData(bucket) {
  const state = bucket?.pacing?.state;
  const hasReset =
    Number.isFinite(Date.parse(bucket?.resets_at ?? "")) || Number.isFinite(bucket?.resets_in_secs);
  return !hasReset && (!state || state === "unknown" || state === "stale");
}

function poolName(bucket) {
  if (isEstimateBucket(bucket)) return "estimate";
  const group = typeof bucket?.group === "string" ? bucket.group.trim() : "";
  return group ? group.replace(/\s+models?$/i, "") : null;
}

function loginName(rep, familyAccounts) {
  const several = familyAccounts.length > 1;
  const named = accountLabel(rep);
  // A config badge or order means the name was chosen, not an upstream org/plan id.
  const configured = Boolean(String(rep?.account_short ?? "").trim()) || Number.isFinite(rep?.account_order);
  if (named && (several || configured)) return named;
  const account = String(rep?.account ?? "");
  if (!several) {
    return rep?.provider !== "omp" && account && account !== "default" && account !== rep?.provider
      ? account
      : null;
  }
  if (rep?.provider === "omp") {
    const idx = familyAccounts.indexOf(account);
    if (idx >= 0 && idx < 26) return String.fromCharCode(65 + idx);
  }
  return account || null;
}

function compareWindows(a, b) {
  const ma = windowMinutes(a) ?? Number.POSITIVE_INFINITY;
  const mb = windowMinutes(b) ?? Number.POSITIVE_INFINITY;
  if (ma !== mb) return ma < mb ? -1 : 1;
  const pa = isEstimateBucket(a) ? 1 : 0;
  const pb = isEstimateBucket(b) ? 1 : 0;
  if (pa !== pb) return pa - pb;
  const ga = String(a?.group ?? "");
  const gb = String(b?.group ?? "");
  if (ga !== gb) return ga.localeCompare(gb);
  return String(a?.id ?? "").localeCompare(String(b?.id ?? ""));
}

/**
 * Group a snapshot's windows by login in a fixed order that never depends on the numbers:
 * Claude logins (by `account_order`, then name), Codex, Antigravity, Copilot, then others.
 * A login is its service plus `account_key` (else provider + account). Each login's windows
 * run shortest first; model caps (`group` tags, see `capModelOf`) hang under their login
 * window as `caps`. Windows without reset data and pacing go to `noData` instead.
 */
export function groupQuotaByLogin(snapshot) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const byKey = new Map();
  for (const bucket of buckets) {
    const family = serviceFamily(bucket);
    const key = `${family}|${bucket?.account_key || `${bucket?.provider}:${bucket?.account}`}`;
    if (!byKey.has(key)) byKey.set(key, { key, family, members: [] });
    byKey.get(key).members.push(bucket);
  }

  const numeric = (a, b) => a.localeCompare(b, undefined, { numeric: true });
  const familyAccounts = new Map();
  for (const entry of byKey.values()) {
    const list = familyAccounts.get(entry.family) ?? [];
    list.push(String(entry.members[0]?.account ?? ""));
    familyAccounts.set(entry.family, list);
  }
  for (const list of familyAccounts.values()) list.sort(numeric);

  const familyRank = (family) => {
    const idx = FAMILY_ORDER.indexOf(family);
    return idx >= 0 ? idx : FAMILY_ORDER.length;
  };
  const entries = [...byKey.values()].map((entry) => {
    const rep = entry.members.find((b) => !isEstimateBucket(b)) ?? entry.members[0];
    const name = loginName(rep, familyAccounts.get(entry.family));
    const title = familyTitle(entry.family);
    const plan = typeof rep?.plan_type === "string" ? rep.plan_type.trim() : "";
    return {
      key: entry.key,
      family: entry.family,
      familyTitle: title,
      name,
      title: name ? `${title} ${name}` : title,
      plan: plan && plan !== "est" && plan !== accountLabel(rep) ? plan : null,
      order: Number.isFinite(rep?.account_order) ? rep.account_order : Number.POSITIVE_INFINITY,
      account: String(rep?.account ?? ""),
      members: entry.members,
    };
  });
  entries.sort((a, b) => {
    const fr = familyRank(a.family) - familyRank(b.family);
    if (fr !== 0) return fr;
    if (a.family !== b.family) return a.family.localeCompare(b.family);
    if (a.order !== b.order) return a.order < b.order ? -1 : 1;
    const na = a.name ?? "";
    const nb = b.name ?? "";
    if (na !== nb) return numeric(na, nb);
    return numeric(a.account, b.account);
  });

  const logins = [];
  const noData = [];
  for (const entry of entries) {
    const members = [...entry.members].sort(compareWindows);
    const parentOf = new Map();
    const capModel = new Map();
    for (const bucket of members) {
      const parent = members.find((p) => capModelOf(bucket, p) !== null) ?? null;
      const model = capModelOf(bucket, parent);
      if (model !== null) {
        parentOf.set(bucket, parent);
        capModel.set(bucket, model);
      }
    }
    const rows = [];
    const rowOf = new Map();
    for (const bucket of members) {
      if (capModel.has(bucket)) continue;
      if (lacksResetData(bucket)) {
        noData.push({ bucket, loginTitle: entry.title, pool: poolName(bucket), label: windowName(bucket) });
        continue;
      }
      const row = { bucket, label: windowName(bucket), pool: poolName(bucket), model: null, caps: [] };
      rows.push(row);
      rowOf.set(bucket, row);
    }
    for (const bucket of members) {
      const model = capModel.get(bucket);
      if (model === undefined) continue;
      const parentRow = rowOf.get(parentOf.get(bucket));
      if (parentRow) {
        parentRow.caps.push({ bucket, model });
      } else {
        rows.push({ bucket, label: windowName(bucket), pool: null, model, caps: [] });
      }
    }
    rows.sort((a, b) => compareWindows(a.bucket, b.bucket));
    for (const row of rows) row.caps.sort((a, b) => a.model.localeCompare(b.model));
    if (rows.length > 0) {
      const { members: _members, order: _order, account: _account, ...login } = entry;
      logins.push({ ...login, rows });
    }
  }
  return { logins, noData };
}

/** One muted line naming every window that has no reset data, or `null` when there is none. */
export function describeNoData(noData) {
  if (!Array.isArray(noData) || noData.length === 0) return null;
  const parts = new Map();
  for (const item of noData) {
    const owner = item.pool ? `${item.loginTitle} ${item.pool}` : item.loginTitle;
    const labels = parts.get(owner) ?? [];
    labels.push(item.label);
    parts.set(owner, labels);
  }
  const text = [...parts].map(([owner, labels]) => `${owner} (${labels.join(", ")})`).join("; ");
  return `${noData.length} window${noData.length === 1 ? "" : "s"} without reset data: ${text}`;
}

function resetTargetMs(resetsInSecs, resetsAt, nowMs) {
  const at = resetsAt ? Date.parse(resetsAt) : Number.NaN;
  if (Number.isFinite(at)) return at;
  return typeof resetsInSecs === "number" && Number.isFinite(resetsInSecs) ? nowMs + resetsInSecs * 1000 : null;
}

/**
 * Local wall-clock reset time: `11:02` within a day, `Tue 09:14` within a week, else `Dec 27`.
 * `null` when the reset is unknown.
 */
export function formatResetClock(resetsInSecs, resetsAt = null, nowMs = Date.now()) {
  const target = resetTargetMs(resetsInSecs, resetsAt, nowMs);
  if (target === null) return null;
  const d = new Date(target);
  const pad = (n) => String(n).padStart(2, "0");
  const clock = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  const secs = (target - nowMs) / 1000;
  if (secs < 86_400) return clock;
  if (secs < 7 * 86_400) return `${DAY_NAMES[d.getDay()]} ${clock}`;
  return `${MONTH_NAMES[d.getMonth()]} ${d.getDate()}`;
}

/** `11:02 (1h 29m)`, or `no reset` when ccstat does not know when the window resets. */
export function formatResetText(bucket, nowMs = Date.now()) {
  const clock = formatResetClock(bucket?.resets_in_secs, bucket?.resets_at ?? null, nowMs);
  if (clock === null) return "no reset";
  return `${clock} (${formatCountdown(bucket?.resets_in_secs, bucket?.resets_at ?? null, nowMs)})`;
}

/**
 * Where an even-pace tick sits on a remaining-quota bar: the share of the window's time still
 * left (ccstat's `pacing.time_remaining_pct`, else from the reset and window length), 0–100.
 * A visual reference only; the bar's colour and every verdict come from `pacing.state`.
 */
export function paceTickPct(bucket, nowMs = Date.now()) {
  const known = clampPctOrNull(bucket?.pacing?.time_remaining_pct);
  if (known !== null) return known;
  const minutes = windowMinutes(bucket);
  const target = resetTargetMs(bucket?.resets_in_secs, bucket?.resets_at ?? null, nowMs);
  if (!minutes || target === null) return null;
  return clampPctOrNull(((target - nowMs) / 1000 / (minutes * 60)) * 100);
}

/** `live` for a fresh uncached read, else `updated 2 min ago`; empty without a snapshot. */
export function formatDataAge(snapshot, nowMs = Date.now()) {
  if (!snapshot) return "";
  const generated = Date.parse(snapshot.generated_at ?? "");
  if (!Number.isFinite(generated)) return "age unknown";
  const secs = Math.max(0, (nowMs - generated) / 1000);
  if (!snapshot.from_cache && secs < 60) return "live";
  if (secs < 60) return "updated just now";
  if (secs < 3_600) return `updated ${Math.floor(secs / 60)} min ago`;
  if (secs < 86_400) return `updated ${Math.floor(secs / 3_600)} h ago`;
  return `updated ${Math.floor(secs / 86_400)} d ago`;
}

/**
 * The answer first: what to use now (ccstat says push / surplus), what to ease off
 * (throttle, or a login window that is empty) and which model caps are empty. Every
 * verdict is ccstat's own `pacing.state`; items keep the fixed login order within a
 * state, most urgent state first.
 */
export function buildVerdicts(snapshot, nowMs = Date.now()) {
  const { logins } = groupQuotaByLogin(snapshot);
  const useNow = [];
  const easeOff = [];
  const modelCap = [];
  const left = (b) => `${formatPctText(b.remaining_pct)} left · resets ${formatResetText(b, nowMs)}`;

  const place = (bucket, title, cap) => {
    const state = bucket?.pacing?.state;
    const item = { id: bucket.id, state, title };
    if (state === "push_hard" || state === "upgrade_tier") {
      useNow.push({ ...item, detail: left(bucket) });
    } else if (state === "throttle") {
      easeOff.push({ ...item, detail: `burning fast · ${left(bucket)}` });
    } else if (state === "exhausted" && cap) {
      const parentState = cap.parent?.pacing?.state;
      const othersFine = Boolean(cap.parent) && parentState !== "exhausted" && cap.parent.remaining_pct !== 0;
      modelCap.push({
        ...item,
        title: `${cap.model} on ${cap.owner}`,
        detail: `until ${formatResetText(bucket, nowMs)}${othersFine ? " · other models fine" : ""}`,
      });
    } else if (state === "exhausted") {
      easeOff.push({ ...item, detail: `empty · back ${formatResetText(bucket, nowMs)}` });
    }
  };

  for (const login of logins) {
    const owner = login.name ?? login.title;
    for (const row of login.rows) {
      const where = `${login.title}${row.pool ? ` ${row.pool}` : ""}`;
      place(
        row.bucket,
        row.model ? `${where} · ${row.model} ${row.label.toLowerCase()}` : `${where} · ${row.label}`,
        row.model ? { model: row.model, owner, parent: null } : null,
      );
      for (const cap of row.caps) {
        place(cap.bucket, `${where} · ${cap.model} cap`, { model: cap.model, owner, parent: row.bucket });
      }
    }
  }
  const byUrgency = (a, b) => stateUrgencyRank(b.state) - stateUrgencyRank(a.state);
  useNow.sort(byUrgency);
  easeOff.sort(byUrgency);
  return { useNow, easeOff, modelCap };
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

/**
 * Compact sidebar pills: one per account, so a second window of one account never hides
 * another account. Each account shows its first window in `parseQuotaSnapshot` order:
 * most urgent pacing state, then the most remaining.
 */
export function formatSidebarPills(snapshot, maxItems = 3, nowMs = Date.now()) {
  const buckets = Array.isArray(snapshot?.buckets) ? snapshot.buckets : [];
  const seen = new Set();
  const perAccount = buckets.filter((b) => {
    const key = `${b?.provider}|${b?.account ?? ""}`;
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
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
