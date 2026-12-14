import type { Context } from "@fuyu/plugin-base";
import { useState, useSyncExternalStore } from "react";
import { bubbleDue } from "./bubble.ts";
import { SettingsIcon, SunsetIcon } from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  evaluateOffWork,
  formatBarClock,
  formatHeroClock,
  formatMoney,
  type OffWorkEvaluation,
} from "./schedule.ts";
import { PAGE_TITLE, text } from "./text.ts";
import { useNow, useOffWork } from "./useOffWork.ts";
import "./styles.css";

const PAGE_ID = "off-work-countdown";

type SettingsOpener = { settings?: { open?: () => unknown } };

function settingsOpener(ctx: Context): (() => unknown) | null {
  const open = (ctx as unknown as SettingsOpener).settings?.open;
  return typeof open === "function" ? () => open.call((ctx as unknown as SettingsOpener).settings) : null;
}

function HeroCard({
  view,
  showSeconds,
  restMode,
  locale,
  onSettings,
}: {
  view: OffWorkEvaluation;
  showSeconds: boolean;
  restMode: "double" | "single" | "alternate";
  locale: "zh-CN" | "en";
  onSettings: (() => unknown) | null;
}) {
  const title = text.phaseTitle(view.phase, view.beforeWork, view.inLunch, view.holidayName);
  const clock = formatHeroClock(view.remainingMs, showSeconds, locale);
  const pct = Math.round(view.workProgress * 100);
  const showProgress = view.todayWorkday && view.phase !== "rest-day";
  const badge = view.makeupWorkdayName !== null
    ? text.makeupTag(view.makeupWorkdayName)
    : restMode === "alternate"
      ? (view.isBigWeek ? text.bigWeekTag : text.smallWeekTag)
      : null;

  return (
    <div className={`fuyu-offwork__hero is-${view.phase}`}>
      <div className="fuyu-offwork__hero-head">
        <div className="fuyu-offwork__hero-meta">
          <span className="fuyu-offwork__hero-title">{title}</span>
          {badge && <span className="fuyu-offwork__badge">{badge}</span>}
        </div>
        {onSettings && (
          <button
            type="button"
            className="fuyu-offwork__icon-btn"
            title={text.settingsTip}
            aria-label={text.settingsTip}
            onClick={() => void onSettings()}
          >
            <SettingsIcon size={13} />
          </button>
        )}
      </div>
      <div className="fuyu-offwork__hero-main">
        <span className="fuyu-offwork__clock">{clock}</span>
        {view.phase === "to-lunch" && view.offWorkRemainingMs !== null && (
          <span className="fuyu-offwork__subclock">
            {text.offWorkSub(formatHeroClock(view.offWorkRemainingMs, false, locale))}
          </span>
        )}
      </div>
      {showProgress && (
        <div className="fuyu-offwork__progress">
          <div className="fuyu-offwork__progress-track" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100} aria-label={text.progressLabel}>
            <div className="fuyu-offwork__progress-fill" style={{ width: `${pct}%` }} />
          </div>
          <span className="fuyu-offwork__progress-pct">{pct}%</span>
        </div>
      )}
    </div>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  const openSettings = settingsOpener(ctx);

  function OffWorkPage() {
    const locale = useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error } = useOffWork(ctx);
    const { settings, holidays } = state;
    const at = useNow(settings.showSeconds || settings.showEarnings);
    const view = evaluateOffWork(at, settings, holidays);

    return (
      <div className="fuyu-offwork">
        <HeroCard
          view={view}
          showSeconds={settings.showSeconds}
          restMode={settings.restMode}
          locale={locale}
          onSettings={openSettings}
        />
        {(view.payday || view.earnings) && (
          <div className="fuyu-offwork__cards">
            {view.payday && (
              <div className="fuyu-offwork__card">
                <span className="fuyu-offwork__card-label">{text.paydayLabel}</span>
                <span className={`fuyu-offwork__card-value${view.payday.isToday ? " is-accent" : ""}`}>
                  {view.payday.isToday ? text.paydayToday : text.paydayIn(view.payday.daysLeft)}
                </span>
                <span className="fuyu-offwork__card-sub">
                  {view.payday.date}{view.payday.adjusted ? ` · ${text.paydayAdjusted}` : ""}
                </span>
              </div>
            )}
            {view.earnings && (
              <div className="fuyu-offwork__card">
                <span className="fuyu-offwork__card-label">{text.earningsLabel}</span>
                <span className="fuyu-offwork__card-value is-accent">
                  {formatMoney(view.earnings.earned, settings.currencySymbol)}
                </span>
                <span className="fuyu-offwork__card-sub">
                  {text.earningsDaily(formatMoney(view.earnings.dailyRate, settings.currencySymbol), view.earnings.workdaysInMonth)}
                </span>
              </div>
            )}
          </div>
        )}
        {error && <p className="fuyu-offwork__error">{error}</p>}
      </div>
    );
  }

  function OffWorkCollapsed() {
    const locale = useSyncExternalStore(onLocaleChange, currentLocale);
    const { state } = useOffWork(ctx);
    const { settings, holidays } = state;
    const at = useNow(settings.showSeconds, settings.showInBar);
    if (!settings.showInBar) return null;
    const view = evaluateOffWork(at, settings, holidays);
    const clock = formatBarClock(view.remainingMs, settings.showSeconds, locale);
    const prefix = text.barPrefix(view.phase, view.beforeWork);
    const tip = `${text.phaseTitle(view.phase, view.beforeWork, view.inLunch, view.holidayName)} · ${clock}`;
    return (
      <span className="fuyu-offwork-chip" title={tip}>
        {settings.barStyle === "icon" && <SunsetIcon size={12} />}
        {settings.barStyle === "label" && <span className="fuyu-offwork-chip__label">{prefix}</span>}
        <span className="fuyu-offwork-chip__time">{clock}</span>
      </span>
    );
  }

  function OffWorkBubble() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state } = useOffWork(ctx);
    const at = useNow(false, state.settings.offWorkBubble);
    const [dismissed, setDismissed] = useState<string | null>(null);
    const view = evaluateOffWork(at, state.settings, state.holidays);
    if (dismissed === view.todayKey || !bubbleDue(view, state.settings, at)) return null;
    return (
      <div className="fuyu-offwork-bubble" role="status">
        <SunsetIcon size={14} />
        <span className="fuyu-offwork-bubble__text">
          <strong>{text.bubbleTitle}</strong>
          <span>{text.bubbleBody}</span>
        </span>
        <button
          type="button"
          className="fuyu-offwork-bubble__close"
          aria-label={text.bubbleClose}
          title={text.bubbleClose}
          onClick={() => setDismissed(view.todayKey)}
        >
          ×
        </button>
      </div>
    );
  }

  ctx.slots.add("island.page/v1", { id: PAGE_ID, title: PAGE_TITLE, component: OffWorkPage, icon: SunsetIcon });
  ctx.slots.add("island.collapsed/v1", {
    id: "off-work-bar",
    hideable: true,
    opens: PAGE_ID,
    component: OffWorkCollapsed,
  });
  ctx.slots.add("island.overlay/v1", { id: "off-work-bubble", component: OffWorkBubble });
}
