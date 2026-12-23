import type { WindowContext } from "@fuyu/plugin-base";
import { useCallback, useEffect, useMemo, useState, useSyncExternalStore } from "react";
import { bindLocale, currentLocale, onLocaleChange } from "./locale.ts";
import { defaultDesktopWidgetItems, widgetIdOf } from "./model.ts";
import { TEXT } from "./text.ts";
import {
  DEFAULT_DESKTOP_OPACITY,
  MAX_DESKTOP_OPACITY,
  MIN_DESKTOP_OPACITY,
  STARTER_WIDGET_CATALOG,
  type BaseWidgetsViewState,
} from "./types.ts";
import "./settings.css";

const AUTO_MONITOR = "__auto__";

const INITIAL_VIEW: BaseWidgetsViewState = {
  supported: true,
  open: false,
  visible: false,
  settings: {
    enabled: false,
    monitorKey: null,
    locked: false,
    opacity: DEFAULT_DESKTOP_OPACITY,
    widgets: defaultDesktopWidgetItems(),
  },
  displays: [],
  externalWidgets: [],
  presets: [],
};

type HostBridge = WindowContext["host"];

function useBaseWidgetsState(host: HostBridge) {
  const [view, setView] = useState<BaseWidgetsViewState>(INITIAL_VIEW);
  const [presetError, setPresetError] = useState<string | null>(null);

  const reload = useCallback(() => {
    void host
      .call<BaseWidgetsViewState>("getState")
      .then((next) => {
        if (next && typeof next === "object") setView(next);
      })
      .catch(() => undefined);
  }, [host]);

  useEffect(() => {
    reload();
    const stop = host.on("stateChanged", () => reload());
    return () => {
      void stop();
    };
  }, [host, reload]);

  const invoke = useCallback(
    async (method: string, params?: Record<string, unknown>): Promise<BaseWidgetsViewState | null> => {
      setPresetError(null);
      try {
        const next = await host.call<BaseWidgetsViewState>(method, params);
        if (next && typeof next === "object") {
          setView(next);
          return next;
        }
        return null;
      } catch (reason) {
        if (method === "savePreset" || method === "deletePreset") setPresetError(reason instanceof Error ? reason.message : String(reason));
        reload();
        return null;
      }
    },
    [host, reload],
  );

  return { view, presetError, invoke };
}

export default function apply(ctx: WindowContext) {
  bindLocale(ctx);
  const host = ctx.host;

  function DesktopFormsRowSection() {
    const locale = useSyncExternalStore(onLocaleChange, currentLocale);
    const copy = TEXT[locale];
    const { view, invoke } = useBaseWidgetsState(host);
    const { settings, supported } = view;

    return (
      <div className="fuyu-base-dw__row">
        <div className="fuyu-base-dw__meta">
          <span className="fuyu-base-dw__label">{copy.formsRowTitle}</span>
          {settings.enabled && settings.widgets.length === 0 ? (
            <span className="fuyu-base-dw__hint">{copy.formsEmptyHint}</span>
          ) : null}
        </div>
        <input
          type="checkbox"
          className="fuyu-base-dw__switch"
          aria-label={copy.formsRowTitle}
          checked={supported && settings.enabled}
          disabled={!supported}
          onChange={(event) => void invoke("setEnabled", { enabled: event.target.checked })}
        />
      </div>
    );
  }

  function DesktopWidgetsFullSection() {
    const locale = useSyncExternalStore(onLocaleChange, currentLocale);
    const copy = TEXT[locale];
    const { view, presetError, invoke } = useBaseWidgetsState(host);
    const { settings, supported, displays, externalWidgets, presets } = view;
    const [presetName, setPresetName] = useState("");
    const [resetAtWidgetsKey, setResetAtWidgetsKey] = useState<string | null>(null);
    const currentWidgetsKey = JSON.stringify(settings.widgets);
    const resetDone = resetAtWidgetsKey !== null && resetAtWidgetsKey === currentWidgetsKey;

    const enabledIds = useMemo(
      () => new Set(settings.widgets.map((item) => widgetIdOf(item))),
      [settings.widgets],
    );

    const activeMonitor = settings.monitorKey && displays.some((d) => d.monitorKey === settings.monitorKey)
      ? settings.monitorKey
      : AUTO_MONITOR;

    return (
      <section className="fuyu-base-dw">
        <div className="fuyu-base-dw__card">
          <h3 className="fuyu-base-dw__heading">{copy.title}</h3>
          <label className="fuyu-base-dw__row">
            <span className="fuyu-base-dw__meta">
              <span className="fuyu-base-dw__label">{copy.enableTitle}</span>
              <span className="fuyu-base-dw__hint">{supported ? copy.enableHint : copy.unsupportedHint}</span>
            </span>
            <input
              type="checkbox"
              className="fuyu-base-dw__switch"
              checked={supported && settings.enabled}
              disabled={!supported}
              onChange={(event) => void invoke("setEnabled", { enabled: event.target.checked })}
            />
          </label>

          {supported && !settings.enabled ? (
            <div className="fuyu-base-dw__row">
              <div className="fuyu-base-dw__meta">
                <span className="fuyu-base-dw__label">{copy.offTitle}</span>
                <span className="fuyu-base-dw__hint">{copy.offDescription}</span>
              </div>
              <button
                type="button"
                className="fuyu-base-dw__btn fuyu-base-dw__btn--accent"
                onClick={() => void invoke("setEnabled", { enabled: true })}
              >
                {copy.offEnableAction}
              </button>
            </div>
          ) : null}

          {supported && settings.enabled ? (
            <>
              {displays.length > 0 ? (
                <label className="fuyu-base-dw__row">
                  <span className="fuyu-base-dw__label">{copy.monitorTitle}</span>
                  <select
                    className="fuyu-base-dw__select"
                    aria-label={copy.monitorTitle}
                    value={activeMonitor}
                    onChange={(event) =>
                      void invoke("setMonitor", {
                        monitorKey: event.target.value === AUTO_MONITOR ? "" : event.target.value,
                      })
                    }
                  >
                    <option value={AUTO_MONITOR}>{copy.monitorAuto}</option>
                    {displays.map((d) => {
                      const dims = `${d.bounds.width}×${d.bounds.height}`;
                      const title = d.name ?? d.id;
                      const label = d.primary ? `${title} (${dims} · ${copy.primaryBadge})` : `${title} (${dims})`;
                      return (
                        <option key={d.monitorKey} value={d.monitorKey}>
                          {label}
                        </option>
                      );
                    })}
                  </select>
                </label>
              ) : null}

              <label className="fuyu-base-dw__row">
                <span className="fuyu-base-dw__label">{`${copy.opacityTitle} · ${settings.opacity}%`}</span>
                <input
                  type="range"
                  className="fuyu-base-dw__range"
                  aria-label={copy.opacityTitle}
                  min={MIN_DESKTOP_OPACITY}
                  max={MAX_DESKTOP_OPACITY}
                  step={2}
                  value={settings.opacity}
                  onChange={(event) => void invoke("setOpacity", { opacity: Number(event.target.value) })}
                />
              </label>

              <label className="fuyu-base-dw__row">
                <span className="fuyu-base-dw__meta">
                  <span className="fuyu-base-dw__label">{copy.lockTitle}</span>
                  <span className="fuyu-base-dw__hint">{copy.lockHint}</span>
                </span>
                <input
                  type="checkbox"
                  className="fuyu-base-dw__switch"
                  checked={settings.locked}
                  onChange={(event) => void invoke("setLocked", { locked: event.target.checked })}
                />
              </label>

              <div className="fuyu-base-dw__divider" />
              <p className="fuyu-base-dw__sub">{copy.widgetsHeading}</p>

              {STARTER_WIDGET_CATALOG.map((item) => {
                const text = copy.starters[item.key];
                return (
                  <label key={item.id} className="fuyu-base-dw__row">
                    <span className="fuyu-base-dw__meta">
                      <span className="fuyu-base-dw__label">{text.label}</span>
                      <span className="fuyu-base-dw__hint">{text.hint}</span>
                    </span>
                    <input
                      type="checkbox"
                      className="fuyu-base-dw__switch"
                      checked={enabledIds.has(item.id)}
                      onChange={(event) =>
                        void invoke("toggleWidget", {
                          widgetId: item.id,
                          enabled: event.target.checked,
                          pluginId: item.pluginId,
                        })
                      }
                    />
                  </label>
                );
              })}

              {externalWidgets.map((item) => (
                <label key={`${item.pluginId}:${item.id}`} className="fuyu-base-dw__row">
                  <span className="fuyu-base-dw__meta">
                    <span className="fuyu-base-dw__label">{item.name}</span>
                    <span className="fuyu-base-dw__hint">{copy.pluginWidgetHint(item.pluginId)}</span>
                  </span>
                  <input
                    type="checkbox"
                    className="fuyu-base-dw__switch"
                    checked={enabledIds.has(item.id)}
                    onChange={(event) =>
                      void invoke("toggleWidget", {
                        widgetId: item.id,
                        enabled: event.target.checked,
                        pluginId: item.pluginId,
                      })
                    }
                  />
                </label>
              ))}

              <div className="fuyu-base-dw__divider" />
              <p className="fuyu-base-dw__sub">{copy.presetsHeading}</p>
              <div className="fuyu-base-dw__preset-bar">
                <input
                  type="text"
                  className="fuyu-base-dw__input"
                  value={presetName}
                  maxLength={40}
                  placeholder={copy.presetPlaceholder}
                  aria-label={copy.presetPlaceholder}
                  onChange={(event) => setPresetName(event.target.value)}
                />
                <button
                  type="button"
                  className="fuyu-base-dw__btn"
                  disabled={!presetName.trim()}
                  onClick={() => {
                    const trimmed = presetName.trim();
                    if (!trimmed) return;
                    void invoke("savePreset", { name: trimmed }).then((next) => {
                      if (next) setPresetName((current) => (current.trim() === trimmed ? "" : current));
                    });
                  }}
                >
                  {copy.savePresetAction}
                </button>
              </div>
              {presetError && <span role="alert" className="fuyu-base-dw__hint is-error">{presetError}</span>}
              {presets.length === 0 ? (
                <span className="fuyu-base-dw__hint">{copy.noPresetsHint}</span>
              ) : (
                presets.map((preset) => (
                  <div key={preset.id} className="fuyu-base-dw__row">
                    <div className="fuyu-base-dw__meta">
                      <span className="fuyu-base-dw__label">{preset.name}</span>
                      <span className="fuyu-base-dw__hint">{copy.presetCount(preset.widgets)}</span>
                    </div>
                    <div className="fuyu-base-dw__preset-actions">
                      <button
                        type="button"
                        className="fuyu-base-dw__btn"
                        onClick={() => void invoke("applyPreset", { id: preset.id })}
                      >
                        {copy.applyPresetAction}
                      </button>
                      <button
                        type="button"
                        className="fuyu-base-dw__btn"
                        onClick={() => void invoke("deletePreset", { id: preset.id })}
                      >
                        {copy.deletePresetAction}
                      </button>
                    </div>
                  </div>
                ))
              )}

              <div className="fuyu-base-dw__divider" />
              <div className="fuyu-base-dw__row">
                <span className="fuyu-base-dw__label">{copy.resetLayout}</span>
                <button
                  type="button"
                  className="fuyu-base-dw__btn"
                  onClick={() => {
                    void invoke("resetLayout").then((next) => {
                      if (next) setResetAtWidgetsKey(JSON.stringify(next.settings.widgets));
                    });
                  }}
                >
                  {resetDone ? copy.resetDone : copy.resetLayout}
                </button>
              </div>
            </>
          ) : null}
        </div>
      </section>
    );
  }

  ctx.slots.add("settings.section/v1", {
    id: "desktopForms.baseDesktopWidgets",
    category: "desktopForms",
    order: 20,
    component: DesktopFormsRowSection,
  });

  ctx.slots.add("settings.section/v1", {
    id: "appearance.baseDesktopWidgets",
    category: "appearance",
    order: 20,
    component: DesktopWidgetsFullSection,
  });

  ctx.slots.add("settings.section/v1", {
    id: "pluginsV3.baseDesktopWidgets",
    category: "pluginsV3",
    order: 10,
    component: DesktopWidgetsFullSection,
  });
}
