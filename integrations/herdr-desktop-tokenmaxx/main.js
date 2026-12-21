// Native Herdr Desktop (dev.herdr.app) GPUI mod for `ccstat quota`.
// Supports both compact sidebar placement (`view: "sidebar"`) and full
// interactive overlay details (`view: "overlay"`), clickable toasts, and
// one-click kickoff prompt copy.

import { View, div } from "gpui-kit";
import { v_flex, h_flex } from "gpui-base";
import {
  exec,
  readTextFile,
  home,
  theme,
  props,
  shared,
  setShared,
  checking,
  window,
  notify,
  playSound,
  setBadge,
  openOverlay,
  closeOverlay,
  run,
  nextCommand,
} from "herdr";
import {
  actionLabel,
  alertDeliveryPlan,
  buildKickoffPrompt,
  classifySummary,
  evaluateDesktopAlerts,
  formatCountdown,
  formatPctText,
  formatSidebarPills,
  isEstimateBucket,
  parseQuotaSnapshot,
  resolveQuotaTarget,
  dialogTargetSource,
  targetLabel,
  labelToastForTarget,
  stateColorKey,
  stateShortTag,
  shortProviderLabel,
} from "./quota-logic.js";

const ALERT_STORAGE_KEY = "tokenmaxx:desktopAlertState:v1";
const TARGET_KEY = "tokenmaxx:target";

// Cooldown state is kept per machine, so one machine's alert never mutes another's.
function alertStorageKey(machine) {
  return machine ? `${ALERT_STORAGE_KEY}:${machine}` : ALERT_STORAGE_KEY;
}

function loadPersistedAlertState(machine) {
  try {
    const raw = localStorage.getItem(alertStorageKey(machine));
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

function savePersistedAlertState(machine, state) {
  try {
    localStorage.setItem(alertStorageKey(machine), JSON.stringify(state));
  } catch {}
}

export default class TokenmaxxMod extends View {
  init(_props, cx) {
    this.snapshot = null;
    this.error = null;
    this.loading = false;
    this.copied = false;
    this.fetchSeq = 0;
    this.lastAlertState = null;
    // `undefined` (not null) so a new card's first evaluation always writes the
    // app-wide badge, clearing one a replaced card may have left behind.
    this.lastDockBadge = undefined;
    this.dialogTarget = null;

    if (checking()) {
      return;
    }

    // The palette opens the dialog without layout props; it reads the sidebar's
    // target ({ machine, ccstatBin }) from here, once, when it opens.
    // The entry is stamped and re-stamped every tick, so a palette dialog
    // ignores a target left behind by a sidebar that is no longer mounted.
    if (this.isSidebarMode()) {
      this.publishTarget();
    } else {
      this.target();
    }

    this.lastAlertState = loadPersistedAlertState(this.target().machine);

    cx.timer.every(30_000, (tickCx) => {
      if (this.isSidebarMode()) {
        this.publishTarget();
      }
      if (window()?.visible === false) {
        return;
      }
      this.refresh(tickCx, { live: false, checkAlerts: true });
    });

    cx.timer.every(60_000, (tickCx) => {
      if (window()?.visible === false || !this.snapshot) {
        return;
      }
      tickCx.notify();
    });

    cx.spawn(async (cmdCx) => {
      for (;;) {
        const command = await nextCommand();
        if (command === "refresh") {
          this.refresh(cmdCx, { live: true, checkAlerts: true });
        } else if (command === "alert") {
          this.refresh(cmdCx, { live: true, checkAlerts: true, forceAlert: true });
        }
      }
    });

    this.refresh(cx, { live: false, checkAlerts: true });
  }

  isSidebarMode() {
    const view = props()?.view;
    return view === "sidebar" || view === "bar";
  }

  // A sidebar card owns toasts unless its layout says `toastOwner: false`.
  isToastOwner() {
    const p = props() ?? {};
    return p.toastOwner === true || (p.view === "sidebar" && p.toastOwner !== false);
  }

  publishTarget() {
    const p = props() ?? {};
    setShared(TARGET_KEY, {
      machine: p.machine ?? null,
      ccstatBin: p.ccstatBin ?? null,
      seenAt: Date.now(),
    });
  }

  // Where ccstat runs: `{ machine, ccstatBin, error }` (see resolveQuotaTarget).
  // A sidebar card follows its own props. A dialog resolves its target once, when
  // it opens, and keeps it: one opened by a card carries that card's machine (even
  // null, i.e. local); one opened from the palette takes the shared sidebar target.
  target() {
    const p = props() ?? {};
    if (this.isSidebarMode()) {
      return resolveQuotaTarget(p);
    }
    if (!this.dialogTarget) {
      this.dialogTarget = resolveQuotaTarget(
        dialogTargetSource(p, shared(TARGET_KEY), Date.now()),
      );
    }
    return this.dialogTarget;
  }

  refresh(cx, { live = false, checkAlerts = true, forceAlert = false } = {}) {
    const seq = ++this.fetchSeq;
    const target = this.target();
    if (target.error) {
      // Never exec with an invalid machine: Herdr would run it locally instead.
      this.loading = false;
      this.error = target.error;
      cx.notify();
      return;
    }
    this.loading = true;
    cx.notify();

    cx.spawn(async (asyncCx) => {
      const nowMs = Date.now();
      let parsed = null;
      let errMsg = null;

      try {
        // ccstat keeps its own short cache, so a remote machine skips this local file and asks ccstat directly.
        if (!live && !target.machine) {
          const userHome = home().replace(/\\/g, "/").replace(/\/$/, "");
          const platform = window()?.platform;
          const candidates =
            platform === "macos"
              ? [
                  `${userHome}/Library/Caches/ccstat/quota-snapshot.json`,
                  `${userHome}/.cache/ccstat/quota-snapshot.json`,
                ]
              : platform === "windows"
                ? [
                    `${userHome}/AppData/Local/ccstat/quota-snapshot.json`,
                    `${userHome}/.cache/ccstat/quota-snapshot.json`,
                  ]
                : [`${userHome}/.cache/ccstat/quota-snapshot.json`];
          for (const cachePath of candidates) {
            const cachedRaw = await readTextFile(cachePath);
            if (cachedRaw) {
              const candidate = parseQuotaSnapshot(cachedRaw, nowMs);
              if (candidate.is_fresh) {
                parsed = candidate;
                break;
              }
            }
          }
        }

        if (!parsed) {
          const args = live ? ["quota", "--json", "--no-cache"] : ["quota", "--json"];
          const res = await exec(target.ccstatBin, args, { timeout: 15_000, on: target.machine });
          if (res.code === 0 && res.stdout) {
            parsed = parseQuotaSnapshot(res.stdout, Date.now());
          } else {
            errMsg = (res.stderr || res.stdout || `ccstat exited ${res.code}`).trim();
          }
        }
      } catch (err) {
        errMsg = err?.message ? String(err.message) : String(err);
      }

      if (seq !== this.fetchSeq) {
        return;
      }

      this.loading = false;
      if (parsed) {
        this.snapshot = parsed;
        this.error = null;
        if (checkAlerts || forceAlert) {
          this.applyAlerts(parsed, { force: forceAlert });
        }
      } else if (errMsg) {
        this.error = errMsg;
      }
      asyncCx.notify();
    });
  }

  applyAlerts(snapshot, { force = false } = {}) {
    const plan = alertDeliveryPlan({
      toastOwner: this.isToastOwner(),
      dockBadge: props()?.dockBadge,
      force,
    });
    if (!plan.evaluate) {
      return;
    }

    const evaluation = evaluateDesktopAlerts(snapshot, this.lastAlertState, {
      cooldownSecs: 1800,
      nowMs: Date.now(),
      force,
    });

    if (plan.badge && evaluation.dockBadge !== this.lastDockBadge) {
      this.lastDockBadge = evaluation.dockBadge;
      setBadge(evaluation.dockBadge);
    }

    // A badge-only card must not consume the toast owner's cooldown state.
    if (!plan.toast) {
      return;
    }
    this.lastAlertState = evaluation.nextState;
    savePersistedAlertState(this.target().machine, evaluation.nextState);

    if (evaluation.toast) {
      // Herdr's toast action (mod.open) can't carry props, so the dialog it opens
      // takes the shared target: re-stamp ours first, and name a remote machine.
      if (this.isSidebarMode()) {
        this.publishTarget();
      }
      notify(labelToastForTarget(evaluation.toast, this.target()));
      if (evaluation.sound) {
        playSound(evaluation.sound);
      }
    }
  }

  openDetails() {
    const own = props() ?? {};
    openOverlay({
      mod: "tokenmaxx",
      // Raw props: the dialog re-validates them, so a bad `machine` errors there too.
      props: { view: "overlay", ccstatBin: own.ccstatBin ?? null, machine: own.machine ?? null },
      kind: "dialog",
      width: 740,
      height: 540,
    });
  }

  renderSidebarCard(t) {
    const nowMs = Date.now();
    const summary = classifySummary(this.snapshot, nowMs);
    const pills = formatSidebarPills(this.snapshot, 8, nowMs);
    const top = summary.topBuckets[0] ?? null;
    const dotColor = this.error
      ? t.blocked
      : top
        ? (t[stateColorKey(top.pacing?.state)] ?? t.muted)
        : t.dim;
    // Unknown (n/a) percentages draw an empty bar but are never labelled 0%.
    const fillPct = top && typeof top.remaining_pct === "number" ? Math.round(top.remaining_pct) : 0;
    const fillPx = Math.max(0, Math.min(220, Math.round((fillPct / 100) * 220)));

    return v_flex()
      .id("tokenmaxx-sidebar-card")
      .size_full()
      .px(10)
      .py(6)
      .gap(4)
      .justify_between()
      .bg(t.chrome)
      .border_t(1)
      .border_color(t.border)
      .cursor_pointer()
      .hover((s) => s.bg(t.hover))
      .tooltip("Open Tokenmaxx Quota Dashboard")
      .on_click(() => this.openDetails())
      .child(
        h_flex()
          .gap(6)
          .items_center()
          .justify_between()
          .child(
            h_flex()
              .gap(6)
              .flex_1()
              .min_w(0)
              .items_center()
              .child(div().size(7).rounded_full().flex_none().bg(dotColor))
              .child(
                div()
                  .flex_1()
                  .min_w(0)
                  .truncate()
                  .text_size(11.5)
                  .font_semibold()
                  .text_color(t.foreground)
                  .child(
                    `${this.target().machine ? `[${this.target().machine}] ` : ""}${
                      this.error
                        ? this.target().error
                          ? "Quota: fix machine prop"
                          : "Quota: check ccstat"
                        : this.snapshot
                          ? summary.headline
                          : "Loading quota…"
                    }`,
                  ),
              ),
          )
          .child(
            div()
              .flex_none()
              .text_size(10.5)
              .text_color(t.dim)
              .child(summary.isStale ? "STALE" : this.loading ? "…" : summary.badge),
          ),
      )
      .child(
        h_flex()
          .flex_wrap()
          .gap_x(8)
          .gap_y(1)
          .items_center()
          .overflow_hidden()
          .when(pills.length > 0, (el) =>
            el.children(
              pills.map((pill) =>
                div()
                  .flex_none()
                  .text_size(10.5)
                  .text_color(t[pill.colorKey] ?? t.muted)
                  .child(`${pill.label} ${pill.pctText}`),
              ),
            ),
          )
          .when(pills.length === 0, (el) =>
            el.child(div().text_size(10.5).text_color(t.dim).child("Click to view windows")),
          ),
      )
      .child(
        div()
          .w(220)
          .h(3)
          .rounded(2)
          .overflow_hidden()
          .bg(t.raised)
          .child(div().h_full().w(fillPx).bg(dotColor)),
      );
  }

  renderBucketRow(t, bucket, idx, nowMs) {
    const state = bucket?.pacing?.state || "unknown";
    const color = t[stateColorKey(state)] ?? t.muted;
    const pctKnown = typeof bucket.remaining_pct === "number";
    const pct = pctKnown ? Math.round(bucket.remaining_pct) : 0;
    const pctText = formatPctText(bucket.remaining_pct);
    const trackW = 132;
    const fillW = Math.max(0, Math.min(trackW, Math.round((pct / 100) * trackW)));
    const reset = formatCountdown(bucket.resets_in_secs, bucket.resets_at ?? null, nowMs);
    const estimate = isEstimateBucket(bucket);
    const providerLabel = shortProviderLabel(bucket, this.snapshot?.buckets);
    // Scoped labels (`claude B/fable`, `claude/est`) already name their group.
    const groupText =
      bucket.group && bucket.group !== "local-est" && !providerLabel.includes("/")
        ? ` · ${bucket.group}`
        : "";

    return h_flex()
      .id(`tm-row-${idx}`)
      .w_full()
      .px(12)
      .py(8)
      .gap(12)
      .items_center()
      .rounded(7)
      .bg(t.surface)
      .border_1()
      .border_color(t.border)
      .child(
        v_flex()
          .flex_1()
          .min_w(0)
          .gap(2)
          .child(
            h_flex()
              .gap(6)
              .items_center()
              .child(div().size(7).rounded_full().flex_none().bg(color))
              .child(
                div()
                  .truncate()
                  .font_semibold()
                  .text_size(13)
                  .text_color(t.foreground)
                  .child(`${providerLabel}${groupText}`),
              )
              .child(
                div()
                  .flex_none()
                  .px(6)
                  .py(1)
                  .rounded(4)
                  .bg(t.raised)
                  .text_size(11)
                  .text_color(t.muted)
                  .child(
                    estimate
                      ? `${bucket.window_label} · local estimate`
                      : bucket.plan_type
                        ? `${bucket.window_label} · ${bucket.plan_type}`
                        : bucket.window_label,
                  ),
              ),
          )
          .child(
            div()
              .truncate()
              .text_size(11.5)
              .text_color(t.muted)
              .child(bucket?.pacing?.recommendation || ""),
          ),
      )
      .child(
        v_flex()
          .w(trackW)
          .flex_none()
          .gap(4)
          .child(
            h_flex()
              .justify_between()
              .text_size(11.5)
              .child(div().font_semibold().text_color(t.foreground).child(`${pctText} left`))
              .child(div().text_color(t.dim).child(reset === "-" ? "no reset" : `in ${reset}`)),
          )
          .child(
            div()
              .w(trackW)
              .h(6)
              .rounded(3)
              .overflow_hidden()
              .bg(t.raised)
              .child(div().h_full().w(fillW).bg(color)),
          ),
      )
      .child(
        div()
          .w(78)
          .flex_none()
          .px(8)
          .py(4)
          .rounded(6)
          .bg(t.raised)
          .text_size(11)
          .font_semibold()
          .text_color(color)
          .child(stateShortTag(state)),
      );
  }

  renderOverlayView(t) {
    const p = props() ?? {};
    const nowMs = Date.now();
    const summary = classifySummary(this.snapshot, nowMs);
    const buckets = this.snapshot?.buckets ?? [];
    const errors = this.snapshot?.provider_errors ?? [];
    const hasPush = summary.pushBuckets.length > 0 || summary.upgradeBuckets.length > 0;
    const promptText = this.snapshot ? buildKickoffPrompt(this.snapshot, nowMs) : "";

    const actionButton = (id, label, primary, onClick) =>
      h_flex()
        .id(id)
        .h(28)
        .px(10)
        .items_center()
        .rounded(6)
        .border_1()
        .border_color(primary ? t.solid : t.input)
        .bg(primary ? t.solid : t.raised)
        .text_size(12)
        .font_medium()
        .text_color(primary ? t.solid_foreground : t.foreground)
        .cursor_pointer()
        .hover((s) => s.opacity(0.88))
        .on_click(onClick)
        .child(label);

    return v_flex()
      .id("tokenmaxx-overlay")
      .size_full()
      .min_h(0)
      .p(16)
      .gap(12)
      .bg(t.popover)
      .text_size(13)
      .child(
        h_flex()
          .gap(10)
          .items_center()
          .justify_between()
          .child(
            v_flex()
              .flex_1()
              .min_w(0)
              .gap(2)
              .child(
                h_flex()
                  .gap(8)
                  .items_center()
                  .child(
                    div()
                      .text_size(16)
                      .font_semibold()
                      .text_color(t.foreground)
                      .child("Tokenmaxx Quota"),
                  )
                  .child(
                    div()
                      .px(7)
                      .py(2)
                      .rounded(5)
                      .bg(t.raised)
                      .text_size(11)
                      .font_semibold()
                      .text_color(
                        summary.pushBuckets.length > 0
                          ? t.working
                          : summary.warningBuckets.length > 0
                            ? t.blocked
                            : t.done,
                      )
                      .child(summary.badge),
                  ),
              )
              .child(
                div()
                  .truncate()
                  .text_size(12)
                  .text_color(t.muted)
                  .child(
                    `${targetLabel(this.target())} · ${
                      this.snapshot
                        ? `${buckets.length} bucket(s) · ${this.snapshot.from_cache ? "cached" : "live"} · ${summary.alertCount} alert(s)${summary.isStale ? " · stale" : ""}`
                        : this.error
                          ? "Failed to load ccstat snapshot"
                          : "Fetching quota windows…"
                    }`,
                  ),
              ),
          )
          .child(
            h_flex()
              .gap(6)
              .flex_none()
              .child(
                actionButton("tm-refresh", this.loading ? "Refreshing…" : "Refresh Live", false, (_e, cx) =>
                  this.refresh(cx, { live: true, checkAlerts: true }),
                ),
              )
              .child(
                actionButton("tm-alert", "Test Alert", false, (_e, cx) =>
                  this.refresh(cx, { live: false, checkAlerts: true, forceAlert: true }),
                ),
              )
              .when(Boolean(p.overlay), (el) =>
                el.child(
                  actionButton("tm-close", "Close", false, () => closeOverlay(p.overlay)),
                ),
              ),
          ),
      )
      .when(Boolean(this.error), (el) =>
        el.child(
          div()
            .p(10)
            .rounded(7)
            .bg(t.surface)
            .border_1()
            .border_color(t.blocked)
            .text_size(12)
            .text_color(t.blocked)
            .child(this.error),
        ),
      )
      .when(Boolean(this.snapshot && hasPush), (el) =>
        el.child(
          h_flex()
            .p(12)
            .gap(10)
            .items_center()
            .justify_between()
            .rounded(8)
            .bg(t.surface)
            .border_1()
            .border_color(t.working)
            .child(
              v_flex()
                .flex_1()
                .min_w(0)
                .gap(2)
                .child(
                  div()
                    .font_semibold()
                    .text_size(12.5)
                    .text_color(t.working)
                    .child("Surplus Headroom Ready — Start Token-Maxxing"),
                )
                .child(
                  div()
                    .text_size(12)
                    .text_color(t.muted)
                    .child(
                      this.snapshot?.alerts?.[0]?.detail ||
                        `Recommended: ${actionLabel(summary.topBuckets[0]?.pacing?.suggested_action)}`,
                    ),
                ),
            )
            .child(
              h_flex()
                .gap(6)
                .flex_none()
                .child(
                  actionButton("tm-copy-prompt", this.copied ? "Copied!" : "Copy Kickoff Prompt", true, (_e, cx) => {
                    cx.write_to_clipboard(promptText);
                    this.copied = true;
                    cx.notify();
                  }),
                )
                .child(
                  actionButton("tm-new-tab", "New Tab", false, () => {
                    if (p.overlay) closeOverlay(p.overlay);
                    run("tab.new", { name: "tokenmaxx" });
                  }),
                ),
            ),
        ),
      )
      .child(
        v_flex()
          .id("tm-list")
          .flex_1()
          .min_h(0)
          .gap(8)
          .overflow_y_scrollbar()
          .when(buckets.length > 0, (el) =>
            el.children(buckets.map((b, i) => this.renderBucketRow(t, b, i, nowMs))),
          )
          .when(buckets.length === 0 && !this.loading && !this.error, (el) =>
            el.child(
              div()
                .p(14)
                .text_color(t.muted)
                .child("No active quota buckets discovered. Run `ccstat quota` in a terminal to verify providers."),
            ),
          )
          .when(errors.length > 0, (el) =>
            el.children(
              errors.map((err, idx) =>
                div()
                  .id(`tm-err-${idx}`)
                  .px(10)
                  .py(6)
                  .rounded(6)
                  .bg(t.surface)
                  .text_size(11.5)
                  .text_color(t.blocked)
                  .child(`Warning · ${err.provider}: ${err.message}`),
              ),
            ),
          ),
      );
  }

  render() {
    const t = theme();
    if (this.isSidebarMode()) {
      return this.renderSidebarCard(t);
    }
    return this.renderOverlayView(t);
  }
}
