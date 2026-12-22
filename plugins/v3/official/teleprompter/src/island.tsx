import type { Context } from "@fuyu/plugin-base";
import { useState, useSyncExternalStore } from "react";
import {
  ChevronIcon,
  PauseIcon,
  PlayIcon,
  PopOutIcon,
  ResetIcon,
  ScrollTextIcon,
  SettingsIcon,
} from "./icons.tsx";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  FONT_MAX,
  FONT_MIN,
  METHODS,
  SPEED_MAX,
  SPEED_MIN,
  activeScriptOf,
  estimateDurationSec,
  fitsWithoutScrolling,
  formatDuration,
  formatPercent,
  scrollDurationSec,
} from "./model.ts";
import { PrompterView } from "./prompterView.tsx";
import { PAGE_TITLE, text } from "./text.ts";
import { usePrompterControls } from "./usePrompterControls.ts";
import { useTeleprompter } from "./useTeleprompter.ts";
import "./styles.css";

const PAGE_ID = "teleprompter";

type SettingsOpener = { settings?: { open?: () => unknown } };

function settingsOpener(ctx: Context): (() => unknown) | null {
  const open = (ctx as unknown as SettingsOpener).settings?.open;
  return typeof open === "function" ? () => open.call((ctx as unknown as SettingsOpener).settings) : null;
}

export default function apply(ctx: Context) {
  bindLocale(ctx);
  const openSettings = settingsOpener(ctx);

  function TeleprompterPage() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, invoke, active, togglePlay: handleTogglePlay, syncProgress: handleSyncProgress, reset: handleReset, stepSpeedBy: handleStepSpeed, stepFontBy: handleStepFont } =
      usePrompterControls(ctx);
    const { settings, playback, scripts } = state;

    const [distancePx, setDistancePx] = useState<number | null>(null);
    const estSec = !active
      ? 0
      : distancePx === null || state.windowOpen
        ? estimateDurationSec(active.body, settings)
        : scrollDurationSec(distancePx, settings.speed);

    return (
      <div className="fuyu-prompter">
        {state.sample && openSettings && active && (
          <div className="fuyu-prompter__sample">
            <span className="fuyu-prompter__sample-text">{text.sampleNotice}</span>
            <button type="button" className="fuyu-prompter__sample-btn" onClick={() => void openSettings()}>
              <span>{text.customize}</span>
              <ChevronIcon size={12} />
            </button>
          </div>
        )}
        {active ? (
          <>
            <div className="fuyu-prompter__head">
              {scripts.length > 1 ? (
                <select
                  className="fuyu-prompter__picker"
                  aria-label={text.switchScript}
                  value={active.id}
                  onChange={(event) => invoke(METHODS.select, { id: event.target.value })}
                >
                  {scripts.map((item) => (
                    <option key={item.id} value={item.id}>
                      {item.title}
                    </option>
                  ))}
                </select>
              ) : (
                <span className="fuyu-prompter__title">{active.title}</span>
              )}
              <div className="fuyu-prompter__head-right">
                <span className="fuyu-prompter__meta">
                  {fitsWithoutScrolling(active.body, estSec) ? text.noScroll : `${formatPercent(playback.progress)} · ${formatDuration(estSec)}`}
                </span>
                {state.canPopOut && !state.windowOpen && (
                  <button
                    type="button"
                    className="fuyu-prompter__icon-btn"
                    title={text.popOut}
                    aria-label={text.popOut}
                    onClick={() => invoke(METHODS.popOut)}
                  >
                    <PopOutIcon size={13} />
                  </button>
                )}
                {openSettings && (
                  <button
                    type="button"
                    className="fuyu-prompter__icon-btn"
                    title={text.settingsTip}
                    aria-label={text.settingsTip}
                    onClick={() => void openSettings()}
                  >
                    <SettingsIcon size={13} />
                  </button>
                )}
              </div>
            </div>
            {state.windowOpen ? (
              <div className="fuyu-prompter__away">
                <p className="fuyu-prompter__note">{text.inWindow}</p>
                <button type="button" className="fuyu-prompter__secondary" onClick={() => invoke(METHODS.popIn)}>
                  {text.popIn}
                </button>
              </div>
            ) : (
            <PrompterView
              script={active}
              settings={settings}
              playback={playback}
              onTogglePlay={handleTogglePlay}
              onSyncProgress={handleSyncProgress}
              onReset={handleReset}
              onStepSpeed={handleStepSpeed}
              onStepFont={handleStepFont}
              onDistance={setDistancePx}
            />
            )}
            <div className="fuyu-prompter__controls">
              <div className="fuyu-prompter__primary-group">
                <button
                  type="button"
                  className="fuyu-prompter__play"
                  onClick={() => handleTogglePlay()}
                  title={playback.playing ? text.pause : text.play}
                >
                  {playback.playing ? <PauseIcon size={12} /> : <PlayIcon size={12} />}
                  <span>{playback.playing ? text.pause : text.play}</span>
                </button>
                <button
                  type="button"
                  className="fuyu-prompter__icon-btn"
                  onClick={handleReset}
                  title={text.reset}
                  aria-label={text.reset}
                >
                  <ResetIcon size={13} />
                </button>
              </div>
              <div className="fuyu-prompter__steppers">
                <div className="fuyu-prompter__stepper" aria-label={text.speed}>
                  <button
                    type="button"
                    className="fuyu-prompter__step-btn"
                    disabled={settings.speed <= SPEED_MIN}
                    onClick={() => handleStepSpeed(-1)}
                    title={text.slower}
                    aria-label={text.slower}
                  >
                    −
                  </button>
                  <span className="fuyu-prompter__step-val">{settings.speed}</span>
                  <button
                    type="button"
                    className="fuyu-prompter__step-btn"
                    disabled={settings.speed >= SPEED_MAX}
                    onClick={() => handleStepSpeed(1)}
                    title={text.faster}
                    aria-label={text.faster}
                  >
                    +
                  </button>
                </div>
                <div className="fuyu-prompter__stepper" aria-label={text.fontSize}>
                  <button
                    type="button"
                    className="fuyu-prompter__step-btn"
                    disabled={settings.fontSize <= FONT_MIN}
                    onClick={() => handleStepFont(-1)}
                    title={text.smallerFont}
                    aria-label={text.smallerFont}
                  >
                    A-
                  </button>
                  <span className="fuyu-prompter__step-val">{settings.fontSize}</span>
                  <button
                    type="button"
                    className="fuyu-prompter__step-btn"
                    disabled={settings.fontSize >= FONT_MAX}
                    onClick={() => handleStepFont(1)}
                    title={text.largerFont}
                    aria-label={text.largerFont}
                  >
                    A+
                  </button>
                </div>
              </div>
            </div>
          </>
        ) : (
          <div className="fuyu-prompter__empty">
            <span className="fuyu-prompter__empty-icon" aria-hidden="true">
              <ScrollTextIcon size={20} />
            </span>
            <p className="fuyu-prompter__empty-title">{text.emptyTitle}</p>
            <p className="fuyu-prompter__note">{openSettings ? text.emptyNote : text.emptyFallback}</p>
            <div className="fuyu-prompter__empty-actions">
              {openSettings && (
                <button type="button" className="fuyu-prompter__go" onClick={() => void openSettings()}>
                  {text.goSettings}
                </button>
              )}
              <button type="button" className="fuyu-prompter__secondary" onClick={() => invoke(METHODS.restoreSample)}>
                {text.loadSample}
              </button>
            </div>
          </div>
        )}
        {error && <p className="fuyu-prompter__note">{error}</p>}
      </div>
    );
  }

  function TeleprompterCollapsed() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state } = useTeleprompter(ctx);
    const { settings, playback, scripts } = state;
    if (!settings.showInBar) return null;
    const active = activeScriptOf(scripts, playback.activeId);
    if (!active) return null;
    const pct = formatPercent(playback.progress);
    const label = playback.playing || playback.progress > 0 ? pct : text.barReady;
    return (
      <span
        className={playback.playing ? "fuyu-prompter-chip is-playing" : "fuyu-prompter-chip"}
        title={`${active.title} · ${pct}`}
      >
        {settings.barStyle === "icon" && <ScrollTextIcon size={12} />}
        {settings.barStyle === "title" && <span className="fuyu-prompter-chip__title">{active.title}</span>}
        <span className="fuyu-prompter-chip__val">{label}</span>
      </span>
    );
  }

  ctx.slots.add("island.page/v1", {
    id: PAGE_ID,
    title: PAGE_TITLE,
    component: TeleprompterPage,
    icon: ScrollTextIcon,
  });
  ctx.slots.add("island.collapsed/v1", {
    id: "teleprompter-bar",
    hideable: true,
    opens: PAGE_ID,
    label: PAGE_TITLE,
    component: TeleprompterCollapsed,
  });
}
