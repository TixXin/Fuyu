import type { Context } from "@fuyu/plugin-base";
import { useSyncExternalStore } from "react";
import { KNOWN_PROVIDERS, providerLabel } from "./agents.ts";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { RETENTION_OPTIONS } from "./model.ts";
import { text } from "./text.ts";
import { useHistory } from "./useHistory.ts";
import "./settings.css";

export default function apply(ctx: Context) {
  bindLocale(ctx);

  function HistorySection() {
    useSyncExternalStore(onLocaleChange, currentLocale);
    const { state, error, patch } = useHistory(ctx);
    const { settings } = state;
    const kept = state.settingsLost ? null : settings.retentionDays;
    const toggleProvider = (provider: string, on: boolean) => {
      const rest = settings.excludedProviders.filter((item) => item !== provider);
      patch({ excludedProviders: on ? rest : [...rest, provider] });
    };
    return (
      <section className="fuyu-ah-set">
        <div className="fuyu-ah-set__group">
          <h3 className="fuyu-ah-set__title">{text.setTitle}</h3>
          {state.settingsLost && (
            <p role="alert" className="fuyu-ah-set__hint is-warn">
              {text.settingsLost}
            </p>
          )}
          <div className="fuyu-ah-set__row">
            <span className="fuyu-ah-set__label">{text.retention}</span>
            <div className="fuyu-ah-set__seg" role="radiogroup" aria-label={text.retention}>
              {RETENTION_OPTIONS.map((days) => (
                <button
                  key={days}
                  type="button"
                  role="radio"
                  aria-checked={days === kept}
                  className={days === kept ? "fuyu-ah-set__seg-item is-on" : "fuyu-ah-set__seg-item"}
                  onClick={() => patch({ retentionDays: days })}
                >
                  {days === 0 ? text.retentionOff : text.retentionDays(days)}
                </button>
              ))}
            </div>
          </div>
          <p className="fuyu-ah-set__hint">{text.retentionHint}</p>
        </div>
        <div className="fuyu-ah-set__group">
          <h3 className="fuyu-ah-set__title">{text.scopeTitle}</h3>
          <p className="fuyu-ah-set__hint">{text.agentsHint}</p>
          <div className="fuyu-ah-set__chips">
            {KNOWN_PROVIDERS.map((provider) => (
              <label key={provider} className="fuyu-ah-set__chip">
                <input
                  type="checkbox"
                  disabled={state.settingsLost}
                  checked={!settings.excludedProviders.includes(provider)}
                  onChange={(event) => toggleProvider(provider, event.target.checked)}
                />
                <span>{providerLabel(provider)}</span>
              </label>
            ))}
          </div>
          <label className="fuyu-ah-set__check">
            <input type="checkbox" disabled={state.settingsLost} checked={settings.includeRemote} onChange={(event) => patch({ includeRemote: event.target.checked })} />
            <span>{text.includeRemote}</span>
          </label>
          <label className="fuyu-ah-set__check">
            <input type="checkbox" disabled={state.settingsLost} checked={settings.recordTitle} onChange={(event) => patch({ recordTitle: event.target.checked })} />
            <span>{text.recordTitle}</span>
          </label>
          <p className="fuyu-ah-set__hint">{text.recordTitleHint}</p>
          <label className="fuyu-ah-set__check">
            <input type="checkbox" disabled={state.settingsLost} checked={settings.followHidden} onChange={(event) => patch({ followHidden: event.target.checked })} />
            <span>{text.followHidden}</span>
          </label>
          <p className="fuyu-ah-set__hint">{text.followHiddenHint}</p>
        </div>
        <p className="fuyu-ah-set__hint">{text.note}</p>
        {error && <p className="fuyu-ah-set__hint is-warn">{error}</p>}
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", { id: "@fuyu/agent-history", category: "pluginsV3", component: HistorySection });
}
