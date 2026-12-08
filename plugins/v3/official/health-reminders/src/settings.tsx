import type { Context } from "@fuyu/plugin-base";
import { useSyncExternalStore, type ReactNode } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  EYE_INTERVAL_CHOICES,
  EYE_REST_CHOICES,
  IDLE_RESET_CHOICES,
  METHODS,
  SEDENTARY_INTERVAL_CHOICES,
  SNOOZE_CHOICES,
  WATER_GOAL_CHOICES,
  WATER_INTERVAL_CHOICES,
  type BarMetric,
  type HealthSettingsPatch,
} from "./model.ts";
import { text } from "./text.ts";
import { useHealth } from "./useHealth.ts";
import "./styles.css";
import "./settings.css";

const BAR_METRICS: readonly BarMetric[] = ["next", "water", "sedentary"];

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="fuyu-health-set__group">
      <h3 className="fuyu-health-set__title">{title}</h3>
      {children}
    </div>
  );
}

function Row({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="fuyu-health-set__row">
      <span className="fuyu-health-set__label">{label}</span>
      <div className="fuyu-health-set__control">{children}</div>
    </div>
  );
}

function Flag({ label, checked, onChange }: { label: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <label className="fuyu-health-set__check">
      <input type="checkbox" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      <span>{label}</span>
    </label>
  );
}

function NumberSelect({
  label,
  value,
  choices,
  caption,
  onPick,
}: {
  label: string;
  value: number;
  choices: readonly number[];
  caption: (n: number) => string;
  onPick: (n: number) => void;
}) {
  return (
    <Row label={label}>
      <select
        className="fuyu-health-set__select"
        aria-label={label}
        value={value}
        onChange={(event) => onPick(Number(event.target.value))}
      >
        {choices.map((n) => (
          <option key={n} value={n}>
            {caption(n)}
          </option>
        ))}
      </select>
    </Row>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function HealthSettingsSection() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { snapshot, error, invoke } = useHealth(ctx);
    const { settings, idleAvailable } = snapshot;
    const patch = (next: HealthSettingsPatch) => invoke(METHODS.setSettings, next);

    return (
      <section className="fuyu-health-set">
        <Group title={text.settings.sedentaryGroup}>
          <Flag
            label={text.settings.enabled}
            checked={settings.sedentary.enabled}
            onChange={(enabled) => patch({ sedentary: { enabled } })}
          />
          {settings.sedentary.enabled && (
            <>
              <NumberSelect
                label={text.settings.workInterval}
                value={settings.sedentary.intervalMinutes}
                choices={SEDENTARY_INTERVAL_CHOICES}
                caption={text.minutes}
                onPick={(intervalMinutes) => patch({ sedentary: { intervalMinutes } })}
              />
              <NumberSelect
                label={text.settings.idleReset}
                value={settings.sedentary.idleResetMinutes}
                choices={IDLE_RESET_CHOICES}
                caption={text.minutes}
                onPick={(idleResetMinutes) => patch({ sedentary: { idleResetMinutes } })}
              />
              <NumberSelect
                label={text.settings.snoozeDuration}
                value={settings.sedentary.snoozeMinutes}
                choices={SNOOZE_CHOICES}
                caption={text.minutes}
                onPick={(snoozeMinutes) => patch({ sedentary: { snoozeMinutes } })}
              />
              {idleAvailable === false && <p className="fuyu-health-set__hint">{text.settings.idleUnsupported}</p>}
            </>
          )}
        </Group>

        <Group title={text.settings.waterGroup}>
          <Flag
            label={text.settings.enabled}
            checked={settings.water.enabled}
            onChange={(enabled) => patch({ water: { enabled } })}
          />
          {settings.water.enabled && (
            <>
              <NumberSelect
                label={text.settings.waterInterval}
                value={settings.water.intervalMinutes}
                choices={WATER_INTERVAL_CHOICES}
                caption={text.minutes}
                onPick={(intervalMinutes) => patch({ water: { intervalMinutes } })}
              />
              <NumberSelect
                label={text.settings.dailyGoal}
                value={settings.water.dailyGoalCups}
                choices={WATER_GOAL_CHOICES}
                caption={text.cups}
                onPick={(dailyGoalCups) => patch({ water: { dailyGoalCups } })}
              />
              <NumberSelect
                label={text.settings.snoozeDuration}
                value={settings.water.snoozeMinutes}
                choices={SNOOZE_CHOICES}
                caption={text.minutes}
                onPick={(snoozeMinutes) => patch({ water: { snoozeMinutes } })}
              />
              <Flag
                label={text.settings.quietAfterGoal}
                checked={settings.water.quietAfterGoal}
                onChange={(quietAfterGoal) => patch({ water: { quietAfterGoal } })}
              />
            </>
          )}
        </Group>

        <Group title={text.settings.eyeGroup}>
          <Flag
            label={text.settings.enabled}
            checked={settings.eyeCare.enabled}
            onChange={(enabled) => patch({ eyeCare: { enabled } })}
          />
          {settings.eyeCare.enabled && (
            <>
              <NumberSelect
                label={text.settings.eyeInterval}
                value={settings.eyeCare.intervalMinutes}
                choices={EYE_INTERVAL_CHOICES}
                caption={text.minutes}
                onPick={(intervalMinutes) => patch({ eyeCare: { intervalMinutes } })}
              />
              <NumberSelect
                label={text.settings.eyeRestSeconds}
                value={settings.eyeCare.restSeconds}
                choices={EYE_REST_CHOICES}
                caption={text.seconds}
                onPick={(restSeconds) => patch({ eyeCare: { restSeconds } })}
              />
              <NumberSelect
                label={text.settings.snoozeDuration}
                value={settings.eyeCare.snoozeMinutes}
                choices={SNOOZE_CHOICES}
                caption={text.minutes}
                onPick={(snoozeMinutes) => patch({ eyeCare: { snoozeMinutes } })}
              />
            </>
          )}
        </Group>

        <Group title={text.settings.behaviorGroup}>
          <Flag
            label={text.settings.pauseOnQuiet}
            checked={settings.pauseOnQuiet}
            onChange={(pauseOnQuiet) => patch({ pauseOnQuiet })}
          />
          <Flag
            label={text.settings.sound}
            checked={settings.sound}
            onChange={(sound) => patch({ sound })}
          />
          <Flag
            label={text.settings.showInBar}
            checked={settings.showInBar}
            onChange={(showInBar) => patch({ showInBar })}
          />
          {settings.showInBar && (
            <Row label={text.settings.barMetric}>
              <div className="fuyu-health-set__seg" role="radiogroup" aria-label={text.settings.barMetric}>
                {BAR_METRICS.map((metric) => (
                  <button
                    key={metric}
                    type="button"
                    role="radio"
                    aria-checked={settings.barMetric === metric}
                    className={settings.barMetric === metric ? "fuyu-health-set__seg-item is-on" : "fuyu-health-set__seg-item"}
                    onClick={() => patch({ barMetric: metric })}
                  >
                    {text.settings.barMetricLabel(metric)}
                  </button>
                ))}
              </div>
            </Row>
          )}
        </Group>

        {error && <p className="fuyu-health__error">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", {
    id: "health-reminders-settings",
    category: "plugins",
    component: HealthSettingsSection,
  });
}
