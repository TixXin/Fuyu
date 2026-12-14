import type { Context } from "@fuyu/plugin-base";
import { useEffect, useSyncExternalStore } from "react";
import { playGentleChime } from "./chime.ts";
import { EyeIcon, HealthIcon, PauseIcon, PlayIcon, SettingsIcon, StandIcon, WaterIcon } from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  METHODS,
  TOPICS,
  activeDueKinds,
  formatCountdown,
  isWaterGoalMet,
  nextUpcoming,
  pauseReasonOf,
  remainingForKind,
  type HealthSnapshot,
  type ReminderKind,
} from "./model.ts";
import { shouldTickBarCountdown, shouldTickPageCountdown } from "./display.ts";
import { PAGE_TITLE, text } from "./text.ts";
import { useHealth, useNow } from "./useHealth.ts";
import "./styles.css";

const PAGE_ID = "health-reminders";

type Invoke = (method: string, params?: unknown) => void;
type SettingsOpener = { settings?: { open?: () => unknown } };

function settingsOpener(ctx: Context): (() => unknown) | null {
  const holder = (ctx as unknown as SettingsOpener).settings;
  const open = holder?.open;
  return typeof open === "function" ? () => open.call(holder) : null;
}

function progressPercent(elapsedMs: number, totalMs: number): number {
  if (totalMs <= 0) return 0;
  return Math.min(100, Math.max(0, Math.round((elapsedMs / totalMs) * 100)));
}

function DueBanner({
  kind,
  snapshot,
  invoke,
}: {
  kind: ReminderKind;
  snapshot: HealthSnapshot;
  invoke: Invoke;
}) {
  const { settings, state } = snapshot;
  const snoozeMin =
    kind === "sedentary"
      ? settings.sedentary.snoozeMinutes
      : kind === "water"
        ? settings.water.snoozeMinutes
        : settings.eyeCare.snoozeMinutes;

  return (
    <div className="fuyu-health__due" role="alert">
      <div className="fuyu-health__due-copy">
        <strong className="fuyu-health__due-title">{text.dueTitle(kind)}</strong>
        <span className="fuyu-health__due-body">
          {text.dueBody(kind, {
            intervalMinutes: settings.sedentary.intervalMinutes,
            cups: state.water.cupsToday,
            goal: settings.water.dailyGoalCups,
            restSeconds: settings.eyeCare.restSeconds,
          })}
        </span>
      </div>
      <div className="fuyu-health__due-actions">
        {kind === "sedentary" && (
          <button type="button" className="fuyu-health__btn is-primary" onClick={() => invoke(METHODS.stand)}>
            {text.stoodUp}
          </button>
        )}
        {kind === "water" && (
          <button type="button" className="fuyu-health__btn is-primary" onClick={() => invoke(METHODS.logWater, { delta: 1 })}>
            {text.addCup}
          </button>
        )}
        {kind === "eyeCare" && (
          <>
            <button type="button" className="fuyu-health__btn is-primary" onClick={() => invoke(METHODS.startEyeRest)}>
              {text.startRest}
            </button>
            <button type="button" className="fuyu-health__btn" onClick={() => invoke(METHODS.completeEyeRest)}>
              {text.restDone}
            </button>
          </>
        )}
        <button type="button" className="fuyu-health__btn" onClick={() => invoke(METHODS.snooze, { kind })}>
          {text.snooze(snoozeMin)}
        </button>
      </div>
    </div>
  );
}

function HealthCard({
  kind,
  icon,
  title,
  value,
  meta,
  percent,
  actionLabel,
  onAction,
  secondary,
}: {
  kind: ReminderKind;
  icon: React.ReactNode;
  title: string;
  value: string;
  meta: string;
  percent: number;
  actionLabel: string;
  onAction: () => void;
  secondary?: React.ReactNode;
}) {
  return (
    <div className={`fuyu-health__card is-${kind}`}>
      <div className="fuyu-health__card-top">
        <div className="fuyu-health__card-title">
          <span className="fuyu-health__card-icon">{icon}</span>
          <span>{title}</span>
        </div>
        <span className="fuyu-health__card-value">{value}</span>
      </div>
      <div className="fuyu-health__meter" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={percent}>
        <div className="fuyu-health__meter-fill" style={{ width: `${percent}%` }} />
      </div>
      <div className="fuyu-health__card-bottom">
        <span className="fuyu-health__card-meta">{meta}</span>
        <div className="fuyu-health__card-actions">
          {secondary}
          <button type="button" className="fuyu-health__btn" onClick={onAction}>
            {actionLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  const openSettings = settingsOpener(ctx);

  function HealthRunner(props: { quiet?: boolean }) {
    const quiet = Boolean(props?.quiet);

    useEffect(() => {
      void ctx.host.call(METHODS.reportQuiet, { quiet }).catch(() => {});
    }, [quiet]);

    useEffect(() => {
      const off = ctx.host.on(TOPICS.chime, () => {
        if (!quiet) playGentleChime();
      });
      return () => {
        void off();
      };
    }, [quiet]);

    return null;
  }

  function HealthPage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { snapshot, error, invoke } = useHealth(ctx);
    const { settings, state, at } = snapshot;
    const baseNow = Date.now() || at;
    const now = useNow(shouldTickPageCountdown(state, settings, baseNow), baseNow);
    const pauseReason = pauseReasonOf(state, settings);
    const dueKinds = pauseReason === "quiet" ? [] : activeDueKinds(state, settings);
    const primaryDue = dueKinds[0] ?? null;
    const anyEnabled = settings.sedentary.enabled || settings.water.enabled || settings.eyeCare.enabled;

    const sedLeft = remainingForKind(state, settings, "sedentary", now);
    const sedTotal = settings.sedentary.intervalMinutes * 60_000;
    const sedPercent = progressPercent(state.sedentary.snoozedUntil !== null ? state.sedentary.elapsedMs : sedTotal - (sedLeft ?? sedTotal), sedTotal);

    const waterGoalMet = isWaterGoalMet(state, settings);
    const waterPercent = progressPercent(state.water.cupsToday, settings.water.dailyGoalCups);

    const eyeLeft = remainingForKind(state, settings, "eyeCare", now);
    const eyeTotal = settings.eyeCare.intervalMinutes * 60_000;
    const eyeResting = state.eyeCare.restingUntil !== null && state.eyeCare.restingUntil > now;
    const eyePercent = eyeResting
      ? progressPercent(settings.eyeCare.restSeconds * 1000 - (eyeLeft ?? 0), settings.eyeCare.restSeconds * 1000)
      : progressPercent(state.eyeCare.snoozedUntil !== null ? state.eyeCare.elapsedMs : eyeTotal - (eyeLeft ?? eyeTotal), eyeTotal);

    return (
      <div className="fuyu-health">
        <div className="fuyu-health__header">
          <div className="fuyu-health__heading">
            <span className="fuyu-health__title">{text.title}</span>
            {pauseReason && <span className="fuyu-health__badge">{text.pauseBadge(pauseReason)}</span>}
          </div>
          <div className="fuyu-health__header-actions">
            <button
              type="button"
              className="fuyu-health__icon-btn"
              title={state.manualPaused ? text.resumeAll : text.pauseAll}
              aria-label={state.manualPaused ? text.resumeAll : text.pauseAll}
              onClick={() => invoke(METHODS.setPaused, { paused: !state.manualPaused })}
            >
              {state.manualPaused ? <PlayIcon size={12} /> : <PauseIcon size={12} />}
            </button>
            {openSettings && (
              <button
                type="button"
                className="fuyu-health__icon-btn"
                title={text.openSettings}
                aria-label={text.openSettings}
                onClick={() => void openSettings()}
              >
                <SettingsIcon size={13} />
              </button>
            )}
          </div>
        </div>

        {eyeResting && (
          <div className="fuyu-health__due is-resting" role="status">
            <div className="fuyu-health__due-copy">
              <strong className="fuyu-health__due-title">{text.restingStatus(formatCountdown(eyeLeft ?? 0))}</strong>
              <span className="fuyu-health__due-body">
                {text.dueBody("eyeCare", { restSeconds: settings.eyeCare.restSeconds })}
              </span>
            </div>
            <div className="fuyu-health__due-actions">
              <button type="button" className="fuyu-health__btn is-primary" onClick={() => invoke(METHODS.completeEyeRest)}>
                {text.restDone}
              </button>
            </div>
          </div>
        )}

        {!eyeResting && primaryDue && <DueBanner kind={primaryDue} snapshot={snapshot} invoke={invoke} />}

        {!anyEnabled ? (
          <div className="fuyu-health__empty">
            <p>{text.allDisabled}</p>
            {openSettings && (
              <button type="button" className="fuyu-health__btn is-primary" onClick={() => void openSettings()}>
                {text.openSettings}
              </button>
            )}
          </div>
        ) : (
          <div className="fuyu-health__list">
            {settings.sedentary.enabled && (
              <HealthCard
                kind="sedentary"
                icon={<StandIcon size={14} />}
                title={text.kindName("sedentary")}
                value={
                  state.sedentary.snoozedUntil !== null
                    ? text.snoozedLabel(formatCountdown(sedLeft ?? 0))
                    : formatCountdown(sedLeft ?? 0)
                }
                meta={text.sedentaryMeta(state.standsToday, settings.sedentary.idleResetMinutes)}
                percent={sedPercent}
                actionLabel={text.stoodUp}
                onAction={() => invoke(METHODS.stand)}
              />
            )}

            {settings.water.enabled && (
              <HealthCard
                kind="water"
                icon={<WaterIcon size={14} />}
                title={text.kindName("water")}
                value={`${state.water.cupsToday}/${settings.water.dailyGoalCups}`}
                meta={
                  waterGoalMet && settings.water.quietAfterGoal
                    ? text.waterGoalDone
                    : text.waterProgress(state.water.cupsToday, settings.water.dailyGoalCups, settings.water.cupMl)
                }
                percent={waterPercent}
                actionLabel={text.addCup}
                onAction={() => invoke(METHODS.logWater, { delta: 1 })}
                secondary={
                  state.water.cupsToday > 0 ? (
                    <button
                      type="button"
                      className="fuyu-health__btn is-ghost"
                      title={text.minusCup}
                      aria-label={text.minusCup}
                      onClick={() => invoke(METHODS.logWater, { delta: -1 })}
                    >
                      -1
                    </button>
                  ) : null
                }
              />
            )}

            {settings.eyeCare.enabled && (
              <HealthCard
                kind="eyeCare"
                icon={<EyeIcon size={14} />}
                title={text.kindName("eyeCare")}
                value={
                  eyeResting
                    ? formatCountdown(eyeLeft ?? 0)
                    : state.eyeCare.snoozedUntil !== null
                      ? text.snoozedLabel(formatCountdown(eyeLeft ?? 0))
                      : formatCountdown(eyeLeft ?? 0)
                }
                meta={text.eyeMeta(state.eyeRestsToday, settings.eyeCare.restSeconds)}
                percent={eyePercent}
                actionLabel={eyeResting ? text.restDone : text.startRest}
                onAction={() => invoke(eyeResting ? METHODS.completeEyeRest : METHODS.startEyeRest)}
              />
            )}
          </div>
        )}

        {error && <p className="fuyu-health__error">{error}</p>}
      </div>
    );
  }

  function HealthCollapsed() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { snapshot } = useHealth(ctx);
    const { settings, state, at } = snapshot;
    const baseNow = Date.now() || at;
    const now = useNow(shouldTickBarCountdown(state, settings, baseNow), baseNow);
    if (!settings.showInBar) return null;
    if (pauseReasonOf(state, settings) === "quiet") return null;

    const due = activeDueKinds(state, settings)[0] ?? null;
    if (due) {
      return (
        <span className="fuyu-health-chip is-due" title={text.dueTitle(due)}>
          <HealthIcon size={12} />
          <span className="fuyu-health-chip__text">{text.barDue(due)}</span>
        </span>
      );
    }

    if (settings.barMetric === "water" && settings.water.enabled) {
      return (
        <span className="fuyu-health-chip" title={text.kindName("water")}>
          <WaterIcon size={12} />
          <span className="fuyu-health-chip__text">{`${state.water.cupsToday}/${settings.water.dailyGoalCups}`}</span>
        </span>
      );
    }

    if (settings.barMetric === "sedentary" && settings.sedentary.enabled) {
      const left = remainingForKind(state, settings, "sedentary", now);
      if (left === null) return null;
      return (
        <span className="fuyu-health-chip" title={text.kindName("sedentary")}>
          <StandIcon size={12} />
          <span className="fuyu-health-chip__text">{formatCountdown(left)}</span>
        </span>
      );
    }

    const upcoming = nextUpcoming(state, settings, now);
    if (!upcoming) return null;
    return (
      <span className="fuyu-health-chip" title={text.kindName(upcoming.kind)}>
        <HealthIcon size={12} />
        <span className="fuyu-health-chip__text">{formatCountdown(upcoming.remainingMs)}</span>
      </span>
    );
  }

  ctx.slots.add("island.runner/v1", { id: "health-reminders-runner", component: HealthRunner });
  ctx.slots.add("island.page/v1", { id: PAGE_ID, title: PAGE_TITLE, component: HealthPage, icon: HealthIcon });
  ctx.slots.add("island.collapsed/v1", {
    id: "health-reminders-bar",
    label: PAGE_TITLE,
    hideable: true,
    opens: PAGE_ID,
    component: HealthCollapsed,
  });
}
