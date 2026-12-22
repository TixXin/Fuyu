import type { Context } from "@fuyu/plugin-base";
import { useState, useSyncExternalStore, type InputHTMLAttributes, type ReactNode } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  CURRENCY_SYMBOLS,
  METHODS,
  type BarStyle,
  type CurrencySymbol,
  type OffWorkSettings,
  type PaydayAdjust,
  type RestMode,
} from "./model.ts";
import { text } from "./text.ts";
import { useOffWork } from "./useOffWork.ts";
import "./settings.css";

type Patch = (patch: Partial<OffWorkSettings>) => void;

function Group({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="fuyu-offwork-set__group">
      <h3 className="fuyu-offwork-set__title">{title}</h3>
      {hint && <p className="fuyu-offwork-set__hint">{hint}</p>}
      {children}
    </div>
  );
}

function Segmented<T extends string>({
  label,
  value,
  options,
  disabled,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly (readonly [T, string])[];
  disabled?: boolean;
  onChange: (next: T) => void;
}) {
  return (
    <div className="fuyu-offwork-set__seg" role="radiogroup" aria-label={label}>
      {options.map(([opt, caption]) => (
        <button
          key={opt}
          type="button"
          role="radio"
          aria-checked={value === opt}
          disabled={disabled}
          className={value === opt ? "fuyu-offwork-set__seg-btn is-on" : "fuyu-offwork-set__seg-btn"}
          onClick={() => onChange(opt)}
        >
          {caption}
        </button>
      ))}
    </div>
  );
}

function Flag({
  checked,
  label,
  disabled,
  onChange,
}: {
  checked: boolean;
  label: string;
  disabled?: boolean;
  onChange: (next: boolean) => void;
}) {
  return (
    <label className={disabled ? "fuyu-offwork-set__check is-disabled" : "fuyu-offwork-set__check"}>
      <input type="checkbox" checked={checked} disabled={disabled} onChange={(e) => onChange(e.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

type DraftInputProps = Omit<InputHTMLAttributes<HTMLInputElement>, "value" | "onChange" | "onBlur"> & {
  value: string | number;
  onCommit: (next: string) => void;
};

function DraftInput({ value, onCommit, ...rest }: DraftInputProps) {
  const [draft, setDraft] = useState<string | null>(null);
  return (
    <input
      {...rest}
      value={draft ?? value}
      onChange={(e) => {
        setDraft(e.target.value);
        if (e.target.value !== "") onCommit(e.target.value);
      }}
      onBlur={() => setDraft(null)}
    />
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function OffWorkSettingsSection() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, invoke } = useOffWork(ctx);
    const { settings, holidaySync } = state;
    const patch: Patch = (next) => invoke(METHODS.setSettings, next);

    const syncNote = holidaySync.status === "loading"
      ? text.holidaysRefreshing
      : holidaySync.status === "error" && holidaySync.error
        ? text.holidaysError(holidaySync.error)
        : holidaySync.years.length > 0
          ? text.holidaysReady(holidaySync.years)
          : text.holidaysIdle;

    return (
      <section className="fuyu-offwork-set">
        <Group title={text.scheduleGroup}>
          <div className="fuyu-offwork-set__row">
            <label className="fuyu-offwork-set__label" htmlFor="ow-start">{text.workStart}</label>
            <DraftInput
              id="ow-start"
              className="fuyu-offwork-set__input"
              type="time"
              value={settings.workStart}
              onCommit={(next) => patch({ workStart: next })}
            />
          </div>
          <div className="fuyu-offwork-set__row">
            <label className="fuyu-offwork-set__label" htmlFor="ow-end">{text.workEnd}</label>
            <DraftInput
              id="ow-end"
              className="fuyu-offwork-set__input"
              type="time"
              value={settings.workEnd}
              onCommit={(next) => patch({ workEnd: next })}
            />
          </div>
          <Flag checked={settings.lunchEnabled} label={text.lunchEnabled} onChange={(lunchEnabled) => patch({ lunchEnabled })} />
          {settings.lunchEnabled && (
            <>
              <div className="fuyu-offwork-set__row">
                <label className="fuyu-offwork-set__label" htmlFor="ow-lunch-start">{text.lunchStart}</label>
                <DraftInput
                  id="ow-lunch-start"
                  className="fuyu-offwork-set__input"
                  type="time"
                  value={settings.lunchStart}
                  onCommit={(next) => patch({ lunchStart: next })}
                />
              </div>
              <div className="fuyu-offwork-set__row">
                <label className="fuyu-offwork-set__label" htmlFor="ow-lunch-end">{text.lunchEnd}</label>
                <DraftInput
                  id="ow-lunch-end"
                  className="fuyu-offwork-set__input"
                  type="time"
                  value={settings.lunchEnd}
                  onCommit={(next) => patch({ lunchEnd: next })}
                />
              </div>
              <Flag
                checked={settings.showLunchCountdown}
                label={text.showLunchCountdown}
                onChange={(showLunchCountdown) => patch({ showLunchCountdown })}
              />
            </>
          )}
        </Group>

        <Group title={text.restGroup}>
          <div className="fuyu-offwork-set__row">
            <span className="fuyu-offwork-set__label">{text.restMode}</span>
            <Segmented<RestMode>
              label={text.restMode}
              value={settings.restMode}
              options={[
                ["double", text.restDouble],
                ["single", text.restSingle],
                ["alternate", text.restAlternate],
              ]}
              onChange={(restMode) => patch({ restMode })}
            />
          </div>
          {settings.restMode === "alternate" && (
            <>
              <div className="fuyu-offwork-set__row">
                <label className="fuyu-offwork-set__label" htmlFor="ow-anchor">{text.bigWeekAnchor}</label>
                <DraftInput
                  id="ow-anchor"
                  className="fuyu-offwork-set__input"
                  type="date"
                  value={settings.bigWeekAnchor}
                  onCommit={(next) => patch({ bigWeekAnchor: next })}
                />
              </div>
              <p className="fuyu-offwork-set__hint">{text.bigWeekAnchorHint}</p>
            </>
          )}
          <Flag checked={settings.useHolidays} label={text.useHolidays} onChange={(useHolidays) => patch({ useHolidays })} />
          {settings.useHolidays && (
            <div className="fuyu-offwork-set__row">
              <span className={holidaySync.status === "error" ? "fuyu-offwork-set__hint is-warn" : "fuyu-offwork-set__hint"}>
                {syncNote}
              </span>
              <button
                type="button"
                className="fuyu-offwork-set__btn"
                disabled={holidaySync.status === "loading"}
                onClick={() => invoke(METHODS.refreshHolidays)}
              >
                {holidaySync.status === "loading" ? text.holidaysRefreshing : text.holidaysRefresh}
              </button>
            </div>
          )}
        </Group>

        <Group title={text.paydayGroup}>
          <Flag checked={settings.paydayEnabled} label={text.paydayEnabled} onChange={(paydayEnabled) => patch({ paydayEnabled })} />
          {settings.paydayEnabled && (
            <>
              <div className="fuyu-offwork-set__row">
                <label className="fuyu-offwork-set__label" htmlFor="ow-payday">{text.paydayDay}</label>
                <DraftInput
                  id="ow-payday"
                  className="fuyu-offwork-set__input fuyu-offwork-set__input--num"
                  type="number"
                  min={1}
                  max={31}
                  value={settings.paydayDay}
                  onCommit={(next) => patch({ paydayDay: Number(next) })}
                />
              </div>
              <div className="fuyu-offwork-set__row">
                <span className="fuyu-offwork-set__label">{text.paydayAdjust}</span>
                <Segmented<PaydayAdjust>
                  label={text.paydayAdjust}
                  value={settings.paydayAdjust}
                  options={[
                    ["before", text.adjustBefore],
                    ["after", text.adjustAfter],
                    ["none", text.adjustNone],
                  ]}
                  onChange={(paydayAdjust) => patch({ paydayAdjust })}
                />
              </div>
            </>
          )}
          <Flag checked={settings.showEarnings} label={text.showEarnings} onChange={(showEarnings) => patch({ showEarnings })} />
          {settings.showEarnings && (
            <>
              <div className="fuyu-offwork-set__row">
                <label className="fuyu-offwork-set__label" htmlFor="ow-salary">{text.monthlySalary}</label>
                <DraftInput
                  id="ow-salary"
                  className="fuyu-offwork-set__input fuyu-offwork-set__input--num"
                  type="number"
                  min={0}
                  step={100}
                  value={settings.monthlySalary}
                  onCommit={(next) => patch({ monthlySalary: Number(next) })}
                />
              </div>
              <div className="fuyu-offwork-set__row">
                <span className="fuyu-offwork-set__label">{text.currency}</span>
                <Segmented<CurrencySymbol>
                  label={text.currency}
                  value={settings.currencySymbol}
                  options={CURRENCY_SYMBOLS.map((sym) => [sym, sym] as const)}
                  onChange={(currencySymbol) => patch({ currencySymbol })}
                />
              </div>
            </>
          )}
        </Group>

        <Group title={text.barGroup} hint={text.barHint}>
          <Flag checked={settings.showInBar} label={text.showInBar} onChange={(showInBar) => patch({ showInBar })} />
          <div className="fuyu-offwork-set__row">
            <span className="fuyu-offwork-set__label">{text.barStyle}</span>
            <Segmented<BarStyle>
              label={text.barStyle}
              value={settings.barStyle}
              disabled={!settings.showInBar}
              options={[
                ["compact", text.styleCompact],
                ["icon", text.styleIcon],
                ["label", text.styleLabel],
              ]}
              onChange={(barStyle) => patch({ barStyle })}
            />
          </div>
          <Flag checked={settings.showSeconds} label={text.showSeconds} onChange={(showSeconds) => patch({ showSeconds })} />
          <Flag checked={settings.offWorkBubble} label={text.offWorkBubble} onChange={(offWorkBubble) => patch({ offWorkBubble })} />
        </Group>

        {error && <p className="fuyu-offwork-set__hint is-warn">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", { id: "off-work-countdown", category: "pluginsV3", component: OffWorkSettingsSection });
}
