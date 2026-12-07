import type { Context } from "@fuyu/plugin-base";
import { useSyncExternalStore, type ReactNode } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import {
  COUNTDOWN_OPTIONS,
  FONT_PRESETS,
  METHODS,
  SPEED_MAX,
  SPEED_MIN,
  SPEED_PRESETS,
  VISIBLE_LINES_OPTIONS,
  type PrompterSettings,
} from "./model.ts";
import { ScriptList } from "./settingsScripts.tsx";
import { text } from "./text.ts";
import { useTeleprompter } from "./useTeleprompter.ts";
import "./settings.css";

type Patch = (patch: Partial<PrompterSettings>) => void;
type FlagKey = "pauseOnHover" | "loop" | "showGuide" | "showProgress" | "mirror" | "showInBar";

function Group({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="fuyu-prompter-set__group">
      <h3 className="fuyu-prompter-set__title">{title}</h3>
      {hint && <p className="fuyu-prompter-set__hint">{hint}</p>}
      {children}
    </div>
  );
}

function Segmented<T extends string | number>({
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
    <div className="fuyu-prompter-set__seg" role="radiogroup" aria-label={label}>
      {options.map(([opt, name]) => (
        <button
          key={String(opt)}
          type="button"
          role="radio"
          aria-checked={value === opt}
          disabled={disabled}
          className={value === opt ? "fuyu-prompter-set__seg-item is-on" : "fuyu-prompter-set__seg-item"}
          onClick={() => onChange(opt)}
        >
          {name}
        </button>
      ))}
    </div>
  );
}

function Choice<K extends keyof PrompterSettings>({
  name,
  label,
  options,
  settings,
  patch,
  disabled,
}: {
  name: K;
  label: string;
  options: readonly (readonly [PrompterSettings[K] & (string | number), string])[];
  settings: PrompterSettings;
  patch: Patch;
  disabled?: boolean;
}) {
  return (
    <div className="fuyu-prompter-set__row">
      <span className="fuyu-prompter-set__label">{label}</span>
      <Segmented
        label={label}
        value={settings[name] as PrompterSettings[K] & (string | number)}
        options={options}
        disabled={disabled}
        onChange={(value) => patch({ [name]: value } as Partial<PrompterSettings>)}
      />
    </div>
  );
}

function Flag({
  name,
  label,
  settings,
  patch,
}: {
  name: FlagKey;
  label: string;
  settings: PrompterSettings;
  patch: Patch;
}) {
  return (
    <label className="fuyu-prompter-set__check">
      <input type="checkbox" checked={settings[name]} onChange={(e) => patch({ [name]: e.target.checked })} />
      <span>{label}</span>
    </label>
  );
}

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function TeleprompterSection() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, setError, invoke } = useTeleprompter(ctx);
    const { settings, playback, scripts } = state;
    const patch: Patch = (next) => invoke(METHODS.setSettings, next);

    const speedPresets: readonly (readonly [number, string])[] = [
      [SPEED_PRESETS[0], text.speedSlow],
      [SPEED_PRESETS[1], text.speedNormal],
      [SPEED_PRESETS[2], text.speedFast],
      [SPEED_PRESETS[3], text.speedRapid],
    ];

    return (
      <section className="fuyu-prompter-set">
        <Group title={text.scriptsTitle} hint={text.scriptsHint}>
          <ScriptList
            scripts={scripts}
            activeId={playback.activeId}
            speed={settings.speed}
            invoke={invoke}
            onError={setError}
          />
        </Group>
        <Group title={text.scrollTitle} hint={text.scrollHint}>
          <div className="fuyu-prompter-set__row">
            <span className="fuyu-prompter-set__label">
              {text.speed} · <span className="fuyu-prompter-set__num">{text.speedUnit(settings.speed)}</span>
            </span>
            <Segmented
              label={text.speed}
              value={settings.speed}
              options={speedPresets}
              onChange={(speed) => patch({ speed })}
            />
          </div>
          <input
            type="range"
            className="fuyu-prompter-set__range"
            aria-label={text.speed}
            min={SPEED_MIN}
            max={SPEED_MAX}
            step={2}
            value={settings.speed}
            onChange={(event) => patch({ speed: Number(event.target.value) })}
          />
          <Choice
            name="countdownSec"
            label={text.countdown}
            options={COUNTDOWN_OPTIONS.map((n) => [n, n === 0 ? text.countdownOff : text.countdownSec(n)] as const)}
            settings={settings}
            patch={patch}
          />
          <Flag name="pauseOnHover" label={text.pauseOnHover} settings={settings} patch={patch} />
          <Flag name="loop" label={text.loop} settings={settings} patch={patch} />
        </Group>
        <Group title={text.displayTitle}>
          <Choice
            name="fontSize"
            label={text.fontSize}
            options={FONT_PRESETS.map((n) => [n, text.fontUnit(n)] as const)}
            settings={settings}
            patch={patch}
          />
          <Choice
            name="lineHeight"
            label={text.lineHeight}
            options={[
              ["compact", text.lineCompact],
              ["normal", text.lineNormal],
              ["relaxed", text.lineRelaxed],
            ]}
            settings={settings}
            patch={patch}
          />
          <Choice
            name="visibleLines"
            label={text.visibleLines}
            options={VISIBLE_LINES_OPTIONS.map((n) => [n, text.linesCount(n)] as const)}
            settings={settings}
            patch={patch}
          />
          <Choice
            name="align"
            label={text.align}
            options={[
              ["center", text.alignCenter],
              ["left", text.alignLeft],
            ]}
            settings={settings}
            patch={patch}
          />
          <Flag name="showGuide" label={text.showGuide} settings={settings} patch={patch} />
          <Flag name="showProgress" label={text.showProgress} settings={settings} patch={patch} />
          <Flag name="mirror" label={text.mirror} settings={settings} patch={patch} />
        </Group>
        <Group title={text.barTitle}>
          <Flag name="showInBar" label={text.showInBar} settings={settings} patch={patch} />
          <Choice
            name="barStyle"
            label={text.barStyle}
            options={[
              ["percent", text.stylePercent],
              ["icon", text.styleIcon],
              ["title", text.styleTitle],
            ]}
            settings={settings}
            patch={patch}
            disabled={!settings.showInBar}
          />
        </Group>
        <Group title={text.voiceTitle}>
          <p className="fuyu-prompter-set__hint">{text.voiceNote}</p>
        </Group>
        {error && <p className="fuyu-prompter-set__hint is-warn">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", { id: "teleprompter", category: "pluginsV3", component: TeleprompterSection });
}
