// Native Herdr Desktop (dev.herdr.app) GPUI mod for `ccstat quota`.
// Supports both compact sidebar placement (`view: "sidebar"`) and full
// interactive overlay details (`view: "overlay"`), clickable toasts, and
// one-click kickoff prompt copy, and an in-app editor for the kickoff prompt
// template (shared with Pi and the Herdr TUI plugin through `ccstat quota prompt`).

import { View, div } from "gpui-kit";
import { v_flex, h_flex, TextareaState, Textarea } from "gpui-base";
import {
  exec,
  readTextFile,
  home,
  theme,
  props,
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
  buildKickoffPrompt,
  classifySummary,
  evaluateDesktopAlerts,
  formatCountdown,
  formatPctText,
  formatSidebarPills,
  isEstimateBucket,
  parseQuotaSnapshot,
  stateColorKey,
  stateShortTag,
} from "./quota-logic.js";

const ALERT_STORAGE_KEY = "tokenmaxx:desktopAlertState:v1";

function loadPersistedAlertState() {
  try {
    const raw = localStorage.getItem(ALERT_STORAGE_KEY);
    return raw ? JSON.parse(raw) : null;
  } catch {
    return null;
  }
}

function savePersistedAlertState(state) {
  try {
    localStorage.setItem(ALERT_STORAGE_KEY, JSON.stringify(state));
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
    this.lastDockBadge = null;
    // Kickoff prompt rendered by ccstat from the user's template (null until loaded,
    // or when this ccstat predates `quota prompt`; the built-in text is used then).
    this.promptText = null;
    this.editingPrompt = false;
    this.promptInfo = null;
    this.promptState = null;
    this.promptBusy = false;
    this.promptNote = null;

    if (checking()) {
      return;
    }

    this.lastAlertState = loadPersistedAlertState();

    cx.timer.every(30_000, (tickCx) => {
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
        } else if (command === "prompt" && this.isToastOwner()) {
          // One instance (the sidebar card) answers the palette entry.
          this.openPromptDialog();
        }
      }
    });

    if (this.isPromptDialog()) {
      this.openPromptEditor(cx);
      return;
    }

    this.refresh(cx, { live: false, checkAlerts: true });
  }

  isPromptDialog() {
    return props()?.view === "prompt";
  }

  openPromptDialog() {
    openOverlay({
      mod: "tokenmaxx",
      props: { view: "prompt", ccstatBin: this.ccstatBin() },
      kind: "dialog",
      width: 680,
      height: 460,
    });
  }

  isSidebarMode() {
    const view = props()?.view;
    return view === "sidebar" || view === "bar";
  }

  isToastOwner() {
    const p = props() ?? {};
    return Boolean(p.toastOwner === true || p.view === "sidebar");
  }

  ccstatBin() {
    return props()?.ccstatBin || "ccstat";
  }

  refresh(cx, { live = false, checkAlerts = true, forceAlert = false } = {}) {
    const seq = ++this.fetchSeq;
    this.loading = true;
    cx.notify();

    cx.spawn(async (asyncCx) => {
      const nowMs = Date.now();
      let parsed = null;
      let errMsg = null;

      try {
        if (!live) {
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
          const res = await exec(this.ccstatBin(), args, { timeout: 15_000 });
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
        if (!this.isSidebarMode()) {
          this.loadPromptText(asyncCx);
        }
        if (checkAlerts || forceAlert) {
          this.applyAlerts(parsed, { force: forceAlert });
        }
      } else if (errMsg) {
        this.error = errMsg;
      }
      asyncCx.notify();
    });
  }

  /** Run `ccstat <args>`; resolves { ok, stdout, error }. Never throws. */
  async runCcstat(args) {
    try {
      const res = await exec(this.ccstatBin(), args, { timeout: 15_000 });
      if (res.code === 0) return { ok: true, stdout: res.stdout || "", error: null };
      return {
        ok: false,
        stdout: "",
        error: (res.stderr || res.stdout || `ccstat exited ${res.code}`).trim(),
      };
    } catch (err) {
      return { ok: false, stdout: "", error: err?.message ? String(err.message) : String(err) };
    }
  }

  /** Fill the kickoff prompt from the cached snapshot and the user's template. */
  loadPromptText(cx) {
    cx.spawn(async (asyncCx) => {
      const res = await this.runCcstat(["quota", "prompt"]);
      this.promptText = res.ok && res.stdout.trim() ? res.stdout.trim() : null;
      asyncCx.notify();
    });
  }

  openPromptEditor(cx) {
    this.editingPrompt = true;
    this.promptBusy = true;
    this.promptNote = null;
    cx.notify();
    cx.spawn(async (asyncCx) => {
      const res = await this.runCcstat(["--json", "quota", "prompt", "show"]);
      this.promptBusy = false;
      let info = null;
      if (res.ok) {
        try {
          info = JSON.parse(res.stdout);
        } catch {}
      }
      if (!info || typeof info.template !== "string") {
        this.promptNote = {
          error: true,
          text: res.error || "This ccstat has no `quota prompt` command. Update ccstat, then try again.",
        };
        asyncCx.notify();
        return;
      }
      this.promptInfo = info;
      if (!this.promptState) {
        this.promptState = TextareaState.new({ value: info.template, rows: 12 });
      } else {
        this.promptState.set_value(info.template);
      }
      this.promptState.focus();
      asyncCx.notify();
    });
  }

  closePromptEditor(cx) {
    const overlay = props()?.overlay;
    if (this.isPromptDialog() && overlay) {
      closeOverlay(overlay);
      return;
    }
    this.editingPrompt = false;
    this.promptNote = null;
    this.promptState?.blur();
    cx.notify();
  }

  savePrompt(cx, { reset = false } = {}) {
    if (this.promptBusy) return;
    const text = reset ? "" : (this.promptState?.value() ?? "");
    const resetting = reset || text.trim() === "";
    this.promptBusy = true;
    this.promptNote = null;
    cx.notify();
    cx.spawn(async (asyncCx) => {
      // `--text=` keeps text that starts with "-" from being read as a flag.
      const res = await this.runCcstat(
        resetting ? ["quota", "prompt", "reset"] : ["quota", "prompt", "set", `--text=${text}`],
      );
      this.promptBusy = false;
      if (!res.ok) {
        this.promptNote = { error: true, text: res.error };
        asyncCx.notify();
        return;
      }
      if (resetting && this.promptInfo) {
        this.promptState?.set_value(this.promptInfo.default_template);
      }
      this.promptInfo = this.promptInfo
        ? {
            ...this.promptInfo,
            custom: !resetting,
            template: resetting ? this.promptInfo.default_template : text,
          }
        : this.promptInfo;
      this.promptNote = {
        error: false,
        text: resetting
          ? "Reset to the default prompt."
          : text.includes("{{targets}}")
            ? "Saved. Pi and the Herdr plugin use this prompt too."
            : "Saved, but without {{targets}} the prompt won't list quota windows.",
      };
      this.loadPromptText(asyncCx);
      asyncCx.notify();
    });
  }

  renderPromptEditor(t, actionButton) {
    const info = this.promptInfo;
    return v_flex()
      .id("tm-prompt-editor")
      .flex_1()
      .min_h(0)
      .gap(8)
      .p(12)
      .rounded(8)
      .bg(t.surface)
      .border_1()
      .border_color(t.border)
      .child(
        h_flex()
          .items_center()
          .justify_between()
          .gap(8)
          .child(
            div()
              .font_semibold()
              .text_size(12.5)
              .text_color(t.foreground)
              .child(info ? (info.custom ? "Kickoff prompt (custom)" : "Kickoff prompt (default)") : "Kickoff prompt"),
          )
          .child(
            div()
              .truncate()
              .min_w(0)
              .text_size(11)
              .text_color(t.dim)
              .child(info?.template_path ?? ""),
          ),
      )
      .child(
        div()
          .text_size(11.5)
          .text_color(t.muted)
          .child("{{targets}} becomes the list of quota windows to spend. Clear it all to go back to the default."),
      )
      .child(
        this.promptState
          ? div()
              .id("tm-prompt-textarea")
              .flex_1()
              .min_h(0)
              .p(8)
              .rounded(6)
              .border_1()
              .border_color(t.input)
              .bg(t.background)
              .cursor_text()
              .child(Textarea.new(this.promptState).size_full().text_size(12).text_color(t.foreground))
          : div()
              .flex_1()
              .p(8)
              .text_size(12)
              .text_color(t.dim)
              .child(this.promptBusy ? "Loading template…" : ""),
      )
      .when(Boolean(this.promptNote), (el) =>
        el.child(
          div()
            .text_size(11.5)
            .text_color(this.promptNote.error ? t.blocked : t.done)
            .child(this.promptNote.text),
        ),
      )
      .child(
        h_flex()
          .gap(6)
          .justify_end()
          .child(
            actionButton("tm-prompt-reset", "Reset to Default", false, (_e, cx) =>
              this.savePrompt(cx, { reset: true }),
            ),
          )
          .child(actionButton("tm-prompt-cancel", "Close", false, (_e, cx) => this.closePromptEditor(cx)))
          .child(
            actionButton(
              "tm-prompt-save",
              this.promptBusy ? "Saving…" : "Save Prompt",
              true,
              (_e, cx) => this.savePrompt(cx),
            ),
          ),
      );
  }

  applyAlerts(snapshot, { force = false } = {}) {
    if (!this.isToastOwner() && !force) {
      return;
    }

    const evaluation = evaluateDesktopAlerts(snapshot, this.lastAlertState, {
      cooldownSecs: 1800,
      nowMs: Date.now(),
      force,
    });
    this.lastAlertState = evaluation.nextState;
    savePersistedAlertState(evaluation.nextState);

    if (props()?.dockBadge === true && evaluation.dockBadge !== this.lastDockBadge) {
      this.lastDockBadge = evaluation.dockBadge;
      setBadge(evaluation.dockBadge);
    }

    if (evaluation.toast) {
      notify(evaluation.toast);
      if (evaluation.sound) {
        playSound(evaluation.sound);
      }
    }
  }

  openDetails() {
    openOverlay({
      mod: "tokenmaxx",
      props: { view: "overlay", ccstatBin: this.ccstatBin() },
      kind: "dialog",
      width: 740,
      height: 540,
    });
  }

  renderSidebarCard(t) {
    const nowMs = Date.now();
    const summary = classifySummary(this.snapshot, nowMs);
    const pills = formatSidebarPills(this.snapshot, 3, nowMs);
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
                    this.error
                      ? "Quota: check ccstat"
                      : this.snapshot
                        ? summary.headline
                        : "Loading quota…",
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
          .gap(8)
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
    const providerLabel =
      (!bucket.account || bucket.account === "default" || bucket.account === bucket.provider
        ? bucket.provider
        : `${bucket.provider}:${bucket.account}`) + (estimate ? "/est" : "");
    const groupText = bucket.group && bucket.group !== "local-est" ? ` · ${bucket.group}` : "";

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
    const promptText =
      this.promptText ?? (this.snapshot ? buildKickoffPrompt(this.snapshot, nowMs) : "");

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
                    this.snapshot
                      ? `${buckets.length} bucket(s) · ${this.snapshot.from_cache ? "cached" : "live"} · ${summary.alertCount} alert(s)${summary.isStale ? " · stale" : ""}`
                      : this.error
                        ? "Failed to load ccstat snapshot"
                        : "Fetching quota windows…",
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
                actionButton("tm-edit-prompt", "Edit Prompt", false, (_e, cx) =>
                  this.editingPrompt ? this.closePromptEditor(cx) : this.openPromptEditor(cx),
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
      .when(this.editingPrompt, (el) => el.child(this.renderPromptEditor(t, actionButton)))
      .when(!this.editingPrompt && Boolean(this.snapshot && hasPush), (el) =>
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
      .when(!this.editingPrompt, (el) => el.child(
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
      ));
  }

  renderPromptDialog(t) {
    const button = (id, label, primary, onClick) =>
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
      .id("tokenmaxx-prompt-dialog")
      .size_full()
      .min_h(0)
      .p(16)
      .gap(12)
      .bg(t.popover)
      .text_size(13)
      .child(div().text_size(16).font_semibold().text_color(t.foreground).child("Tokenmaxx Kickoff Prompt"))
      .child(this.renderPromptEditor(t, button));
  }

  render() {
    const t = theme();
    if (this.isSidebarMode()) {
      return this.renderSidebarCard(t);
    }
    if (this.isPromptDialog()) {
      return this.renderPromptDialog(t);
    }
    return this.renderOverlayView(t);
  }
}
