// Native Herdr Desktop (dev.herdr.app) GPUI mod for `ccstat quota`.
// Supports both compact sidebar placement (`view: "sidebar"`) and full
// interactive overlay details (`view: "overlay"`), clickable toasts, and
// one-click kickoff prompt copy.

import { View, div } from "gpui-kit";
import { v_flex, h_flex, Popup } from "gpui-base";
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
  buildKickoffPrompt,
  buildVerdicts,
  classifySummary,
  describeNoData,
  evaluateDesktopAlerts,
  formatDataAge,
  formatPctText,
  formatResetText,
  formatSidebarPills,
  groupQuotaByLogin,
  paceTickPct,
  parseQuotaSnapshot,
  stateColorKey,
} from "./quota-logic.js";

const ALERT_STORAGE_KEY = "tokenmaxx:desktopAlertState:v1";
const MACHINE_KEY = "tokenmaxx:machine";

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
    this.menuOpen = false;
    this.menuClosedAt = 0;
    // The dialog takes the keyboard for R / C / Esc.
    this.handle = cx.focus_handle();

    if (checking()) {
      return;
    }

    if (!this.isSidebarMode()) {
      this.handle.focus();
    }

    // The palette opens the dialog without layout props; it reads the sidebar's machine from here.
    if (this.isSidebarMode()) {
      setShared(MACHINE_KEY, this.machine());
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

  ccstatBin() {
    return props()?.ccstatBin || "ccstat";
  }

  // A Herdr machine name: run ccstat there instead of on the computer showing the window.
  // A dialog opened by a card carries the card's machine, even when it is null (local);
  // only a dialog opened without it (from the palette) falls back to the sidebar's.
  machine() {
    const p = props() ?? {};
    if ("machine" in p || this.isSidebarMode()) {
      return p.machine || null;
    }
    return shared(MACHINE_KEY) || null;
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
        // ccstat keeps its own short cache, so a remote machine skips this local file and asks ccstat directly.
        if (!live && !this.machine()) {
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
          const res = await exec(this.ccstatBin(), args, { timeout: 15_000, on: this.machine() });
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
      props: { view: "overlay", ccstatBin: this.ccstatBin(), machine: this.machine() },
      kind: "dialog",
      width: 760,
      height: 700,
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

  // Every colour below is ccstat's own pacing state for that bucket; nothing re-derives it.
  tone(t, state) {
    return t[stateColorKey(state)] ?? t.muted;
  }

  copyPrompt(cx) {
    if (!this.snapshot) return;
    cx.write_to_clipboard(buildKickoffPrompt(this.snapshot, Date.now()));
    this.copied = true;
    cx.notify();
  }

  closeMenu(cx) {
    this.menuOpen = false;
    this.menuClosedAt = Date.now();
    cx.notify();
  }

  onOverlayKey(e, cx) {
    const key = e.keystroke;
    if (key === "escape") {
      if (this.menuOpen) this.closeMenu(cx);
      else if (props()?.overlay) closeOverlay(props().overlay);
    } else if (key === "r") {
      this.refresh(cx, { live: true, checkAlerts: true });
    } else if (key === "c") {
      this.copyPrompt(cx);
    } else {
      return;
    }
    cx.stop_propagation();
  }

  button(t, id, label, { primary = false, hint = null, tooltip = null, onClick }) {
    return h_flex()
      .id(id)
      .flex_none()
      .h(26)
      .px(10)
      .gap(8)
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
      .when(Boolean(tooltip), (el) => el.tooltip(tooltip))
      .on_click(onClick)
      .child(label)
      .when(Boolean(hint), (el) => el.child(div().text_size(10.5).opacity(0.6).child(hint)));
  }

  renderMoreMenu(t) {
    const p = props() ?? {};
    const trigger = h_flex()
      .id("tm-more")
      .flex_none()
      .w(28)
      .h(26)
      .items_center()
      .justify_center()
      .rounded(6)
      .border_1()
      .border_color(t.input)
      .bg(this.menuOpen ? t.hover : t.raised)
      .text_size(14)
      .text_color(t.muted)
      .cursor_pointer()
      .hover((s) => s.bg(t.hover))
      .tooltip("More actions")
      .on_click((_e, cx) => {
        // The press that closed the menu from outside lands here too; don't reopen it.
        if (Date.now() - (this.menuClosedAt ?? 0) < 250) return;
        this.menuOpen = !this.menuOpen;
        cx.notify();
      })
      .child("⋯");
    const item = (id, label, detail, onClick) =>
      v_flex()
        .id(id)
        .px(10)
        .py(6)
        .gap(1)
        .rounded(6)
        .cursor_pointer()
        .hover((s) => s.bg(t.hover))
        .on_click(onClick)
        .child(div().text_size(12.5).text_color(t.foreground).child(label))
        .child(div().text_size(11).text_color(t.dim).child(detail));
    const menu = v_flex()
      .id("tm-more-menu")
      .w(240)
      .mt(4)
      .p(4)
      .gap(2)
      .rounded(8)
      .bg(t.raised)
      .border_1()
      .border_color(t.input)
      .on_mouse_down_out((_e, cx) => this.closeMenu(cx))
      .child(
        item("tm-alert", "Send test alert", "Toast the current alerts now", (_e, cx) => {
          this.closeMenu(cx);
          this.refresh(cx, { live: false, checkAlerts: true, forceAlert: true });
        }),
      )
      .child(
        item("tm-new-tab", "New tab for token-maxxing", "Closes this dialog", () => {
          if (p.overlay) closeOverlay(p.overlay);
          run("tab.new", { name: "tokenmaxx" });
        }),
      );
    return Popup.new("tm-more-popup", trigger)
      .anchor("top_right")
      .when(Boolean(this.menuOpen), (el) => el.content(menu));
  }

  // Remaining-quota bar with an even-pace tick: the share of the window's time still left.
  renderBar(t, id, bucket, color, nowMs, thickness) {
    const pct = typeof bucket.remaining_pct === "number" ? bucket.remaining_pct : 0;
    const tick = paceTickPct(bucket, nowMs);
    const height = thickness + 6;
    return div()
      .id(id)
      .flex_1()
      .min_w(0)
      .h(height)
      .relative()
      .when(tick !== null, (el) =>
        el.tooltip(`Tick = even pace: ${Math.round(tick)}% of this window's time is left`),
      )
      .child(
        div()
          .absolute()
          .left(0)
          .right(0)
          .top(3)
          .h(thickness)
          .rounded(thickness / 2)
          .overflow_hidden()
          .bg(t.raised)
          .child(div().h_full().w(`${pct}%`).bg(color)),
      )
      .when(tick !== null, (el) =>
        el.child(
          div()
            .absolute()
            .top(0)
            .left(`${tick}%`)
            .w(2)
            .h(height)
            .rounded(1)
            .bg(t.foreground)
            .opacity(0.7),
        ),
      );
  }

  renderWindowRow(t, row, nowMs) {
    const b = row.bucket;
    const color = this.tone(t, b.pacing?.state);
    const label = row.model ? `${row.label} · ${row.model} cap` : row.label;
    return h_flex()
      .h(22)
      .gap(12)
      .items_center()
      .child(
        h_flex()
          .w(150)
          .flex_none()
          .min_w(0)
          .gap(6)
          .items_center()
          .child(div().flex_none().text_size(12.5).text_color(t.foreground).child(label))
          .when(Boolean(row.pool), (el) =>
            el.child(div().min_w(0).truncate().text_size(11.5).text_color(t.dim).child(row.pool)),
          ),
      )
      .child(this.renderBar(t, `tm-bar-${b.id}`, b, color, nowMs, 6))
      .child(
        h_flex()
          .w(196)
          .flex_none()
          .justify_end()
          .gap(5)
          .text_size(12)
          .child(div().font_semibold().text_color(t.foreground).child(formatPctText(b.remaining_pct)))
          .child(div().text_color(t.muted).child(`· ${formatResetText(b, nowMs)}`)),
      );
  }

  renderCapRow(t, cap, nowMs) {
    const b = cap.bucket;
    const color = this.tone(t, b.pacing?.state);
    const empty = b.pacing?.state === "exhausted";
    return h_flex()
      .h(18)
      .gap(12)
      .items_center()
      .child(
        div()
          .w(150)
          .flex_none()
          .pl(14)
          .truncate()
          .text_size(11.5)
          .text_color(empty ? color : t.muted)
          .child(`↳ ${cap.model} cap`),
      )
      .child(this.renderBar(t, `tm-bar-${b.id}`, b, color, nowMs, 3))
      .child(
        h_flex()
          .w(196)
          .flex_none()
          .justify_end()
          .gap(5)
          .text_size(11.5)
          .child(div().text_color(empty ? color : t.muted).child(formatPctText(b.remaining_pct)))
          .child(div().text_color(t.dim).child(`· ${formatResetText(b, nowMs)}`)),
      );
  }

  renderLogin(t, login, nowMs) {
    return v_flex()
      .gap(3)
      .child(
        h_flex()
          .gap(6)
          .pb(2)
          .items_center()
          .text_size(11)
          .font_semibold()
          .child(div().text_color(t.muted).child(login.familyTitle.toUpperCase()))
          .when(Boolean(login.name), (el) =>
            el
              .child(div().text_color(t.dim).child("·"))
              .child(div().text_color(t.foreground).child(login.name)),
          )
          .child(div().flex_1())
          .when(Boolean(login.plan), (el) =>
            el.child(div().font_normal().text_color(t.dim).child(login.plan)),
          ),
      )
      .children(
        login.rows.flatMap((row) => [
          this.renderWindowRow(t, row, nowMs),
          ...row.caps.map((cap) => this.renderCapRow(t, cap, nowMs)),
        ]),
      );
  }

  renderVerdictCard(t, key, label, color, items, action = null) {
    const shown = items.slice(0, 3);
    return v_flex()
      .id(`tm-card-${key}`)
      .flex_1()
      .min_w(0)
      .p(12)
      .gap(8)
      .rounded(8)
      .bg(t.surface)
      .border_1()
      .border_color(t.border)
      .child(div().text_size(10.5).font_semibold().text_color(color).child(label))
      .children(
        shown.map((item) =>
          h_flex()
            .gap(8)
            .items_start()
            .child(div().mt(5).size(6).flex_none().rounded_full().bg(this.tone(t, item.state)))
            .child(
              v_flex()
                .flex_1()
                .min_w(0)
                .gap(1)
                .child(
                  div()
                    .truncate()
                    .text_size(12.5)
                    .font_semibold()
                    .text_color(t.foreground)
                    .child(item.title),
                )
                .child(div().text_size(11.5).text_color(t.muted).child(item.detail)),
            ),
        ),
      )
      .when(items.length > shown.length, (el) =>
        el.child(div().text_size(11).text_color(t.dim).child(`+${items.length - shown.length} more below`)),
      )
      .when(Boolean(action), (el) => el.child(h_flex().pt(2).child(action)));
  }

  renderOverlayView(t) {
    const p = props() ?? {};
    const nowMs = Date.now();
    const snapshot = this.snapshot;
    const { logins, noData } = groupQuotaByLogin(snapshot);
    const verdicts = buildVerdicts(snapshot, nowMs);
    const noDataLine = describeNoData(noData);
    const errors = snapshot?.provider_errors ?? [];
    const stale = Boolean(snapshot?.is_stale);
    const ageText = snapshot
      ? `${formatDataAge(snapshot, nowMs)}${stale ? " · stale" : ""}`
      : this.error
        ? "could not read ccstat"
        : "loading…";

    const cards = [];
    if (verdicts.useNow.length > 0) {
      cards.push(
        this.renderVerdictCard(
          t,
          "use",
          "USE NOW",
          t.ansi2,
          verdicts.useNow,
          this.button(t, "tm-copy-prompt", this.copied ? "Copied" : "Copy kickoff prompt", {
            primary: true,
            hint: "C",
            onClick: (_e, cx) => this.copyPrompt(cx),
          }),
        ),
      );
    }
    if (verdicts.easeOff.length > 0) {
      cards.push(this.renderVerdictCard(t, "ease", "EASE OFF", t.working, verdicts.easeOff));
    }
    if (verdicts.modelCap.length > 0) {
      cards.push(this.renderVerdictCard(t, "cap", "MODEL CAP", t.blocked, verdicts.modelCap));
    }

    return v_flex()
      .id("tokenmaxx-overlay")
      .track_focus(this.handle)
      .on_key_down((e, cx) => this.onOverlayKey(e, cx))
      .size_full()
      .min_h(0)
      .bg(t.popover)
      .text_size(13)
      .child(
        h_flex()
          .px(18)
          .pt(14)
          .pb(12)
          .gap(8)
          .items_center()
          .child(
            h_flex()
              .flex_1()
              .min_w(0)
              .gap(10)
              .items_center()
              .child(div().flex_none().text_size(15).font_semibold().text_color(t.foreground).child("Token budget"))
              .child(
                div()
                  .truncate()
                  .text_size(12)
                  .text_color(stale ? t.working : t.dim)
                  .child(ageText),
              ),
          )
          .child(
            this.button(t, "tm-refresh", this.loading ? "Refreshing…" : "Refresh", {
              hint: "R",
              tooltip: "Ask ccstat for a live read",
              onClick: (_e, cx) => this.refresh(cx, { live: true, checkAlerts: true }),
            }),
          )
          .child(this.renderMoreMenu(t))
          .when(Boolean(p.overlay), (el) =>
            el.child(
              h_flex()
                .id("tm-close")
                .flex_none()
                .w(26)
                .h(26)
                .items_center()
                .justify_center()
                .rounded(6)
                .text_size(13)
                .text_color(t.dim)
                .cursor_pointer()
                .hover((s) => s.bg(t.hover).text_color(t.foreground))
                .tooltip("Close (Esc)")
                .on_click(() => closeOverlay(p.overlay))
                .child("✕"),
            ),
          ),
      )
      .when(Boolean(this.error), (el) =>
        el.child(
          div()
            .mx(18)
            .mb(10)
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
      .when(cards.length > 0, (el) => el.child(h_flex().px(18).pb(14).gap(10).items_stretch().children(cards)))
      .when(Boolean(snapshot) && cards.length === 0, (el) =>
        el.child(
          div()
            .px(18)
            .pb(12)
            .text_size(12.5)
            .text_color(t.muted)
            .child("Nothing to act on: every window is on pace."),
        ),
      )
      .child(
        v_flex()
          .id("tm-list")
          .flex_1()
          .min_h(0)
          .px(18)
          .pt(12)
          .pb(14)
          .gap(12)
          .border_t(1)
          .border_color(t.border)
          .overflow_y_scrollbar()
          .children(logins.map((login) => this.renderLogin(t, login, nowMs)))
          .when(Boolean(snapshot) && logins.length === 0 && !this.loading, (el) =>
            el.child(
              div()
                .text_color(t.muted)
                .child("No quota windows found. Run `ccstat quota` in a terminal to check providers."),
            ),
          )
          .when(Boolean(noDataLine), (el) =>
            el.child(div().text_size(11.5).text_color(t.dim).child(noDataLine)),
          )
          .when(errors.length > 0, (el) =>
            el.children(
              errors.map((err) =>
                div().text_size(11.5).text_color(t.blocked).child(`${err.provider}: ${err.message}`),
              ),
            ),
          ),
      )
      .child(
        h_flex()
          .px(18)
          .py(7)
          .gap(10)
          .items_center()
          .border_t(1)
          .border_color(t.border)
          .text_size(11)
          .text_color(t.dim)
          .child(div().flex_1().child("R refresh · C copy kickoff prompt · Esc close"))
          .when(this.copied, (el) => el.child(div().text_color(t.ansi2).child("Kickoff prompt copied"))),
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
