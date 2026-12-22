import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useFlash } from "../../../components/settings/useFlash";
import { useLocale, useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { onSectionFocus, takePendingSection } from "../../../lib/settings/sectionFocus";
import { registerDesktopWidgetsBridge, type DesktopWidgetsPinSnapshot } from "../../plugin-kernel/desktopWidgetsBridge";
import { dormantDesktopWidgets, useDormantSlots, wakePluginClient } from "../../plugin-kernel/dormantSlots";
import { desktopFormRows, settingsRunners, settingsSections } from "../../plugin-kernel/settingsSlots";
import { localizedTitle } from "../../plugin-kernel/slotTitle";
import {
  askPluginDesktopWidgets,
  getDesktopWidgetsStatus,
  listDesktopWidgetMonitors,
  listenDesktopWidgetsMonitors,
  setDesktopWidgetsEnabled,
  subscribePluginDesktopWidgets,
  type PluginDesktopWidgetInfo,
} from "../api";
import {
  DEFAULT_DESKTOP_OPACITY,
  MAX_DESKTOP_OPACITY,
  MIN_DESKTOP_OPACITY,
  placeStarterWidgets,
  resetDesktopWidgetLayout,
  toggleDesktopWidget,
  widgetIdOf,
} from "../layout";
import { matchMonitorKey } from "../monitorMatch";
import { requestedMonitorKeys } from "../monitors";
import { firstWidgetIdOf, pluginIdOf, settlePluginWidgetIds, standsForWholePlugin } from "../pluginWidgetIds";
import {
  loadDesktopWidgetsSettings,
  saveDesktopWidgetsSettings,
  subscribeDesktopWidgetsSettings,
  useDesktopWidgetsSettings,
} from "../storage";
import { starterDesktopWidgetsFromManifest } from "../manifestCatalog";
import type {
  DesktopMonitorInfo,
  DesktopWidgetsStatus,
} from "../types";
import { OWNER } from "./owner.ts";
import "./settings.css";

const AUTO_MONITOR_VALUE = "__auto__";

function DesktopWidgetsSettingsSection({ onOpenDesktopWidgetMarket }: { onOpenDesktopWidgetMarket?: () => void }) {
  const { locale } = useLocale();
  const t = useTranslation().desktopWidgets;
  const layoutResetLabel = useTranslation().settings.layout.resetToDefault;
  const { settings, save } = useDesktopWidgetsSettings();
  const dormant = useDormantSlots();
  const [status, setStatus] = useState<DesktopWidgetsStatus>({
    supported: true,
    open: false,
    visible: false,
    suspended: false,
    monitorKey: null,
    platform: isMacOS ? "macos" : "windows",
  });
  const [monitors, setMonitors] = useState<DesktopMonitorInfo[]>([]);
  const [pluginWidgets, setPluginWidgets] = useState<PluginDesktopWidgetInfo[]>([]);
  const [resetFlashed, flashReset] = useFlash<boolean>();
  const sectionRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const scroll = () => sectionRef.current?.scrollIntoView?.({ block: "start" });
    if (takePendingSection(OWNER)) scroll();
    return onSectionFocus((section) => {
      if (section === OWNER) scroll();
    });
  }, []);

  useEffect(() => {
    let alive = true;
    let stopMonitors: (() => void) | null = null;
    let stopPluginWidgets: (() => void) | null = null;
    void getDesktopWidgetsStatus()
      .then((next) => {
        if (alive) setStatus(next);
      })
      .catch(() => undefined);
    void listDesktopWidgetMonitors()
      .then((list) => {
        if (alive) setMonitors(list);
      })
      .catch(() => undefined);
    void listenDesktopWidgetsMonitors((list) => {
      if (alive) setMonitors(list);
    })
      .then((unlisten) => {
        if (alive) stopMonitors = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    void subscribePluginDesktopWidgets((list) => {
      if (alive) setPluginWidgets(list);
    })
      .then((unlisten) => {
        if (alive) stopPluginWidgets = unlisten;
        else unlisten();
      })
      .catch(() => undefined);
    return () => {
      alive = false;
      stopMonitors?.();
      stopPluginWidgets?.();
    };
  }, []);

  const starterWidgets = useMemo(() => starterDesktopWidgetsFromManifest(), []);
  const starterIds = useMemo(() => new Set(starterWidgets.map((item) => item.id)), [starterWidgets]);
  const externalPluginWidgets = useMemo(() => {
    const out = pluginWidgets.filter((item) => !starterIds.has(item.id));
    const seenOwners = new Set(out.map((item) => item.owner));
    const seenIds = new Set(out.map((item) => item.id));
    for (const entry of dormantDesktopWidgets(dormant)) {
      const id = entry.plugin === "@fuyu/weather" ? "weather" : entry.plugin;
      if (starterIds.has(id) || seenOwners.has(entry.plugin) || seenIds.has(id)) continue;
      const label = localizedTitle(entry.displayName, locale) ?? entry.plugin;
      const size = entry.desktopWidgets?.defaultSize ?? "m";
      out.push({ id, owner: entry.plugin, name: label, plugin: label, sizes: [size] });
      seenOwners.add(entry.plugin);
      seenIds.add(id);
    }
    return out;
  }, [dormant, locale, pluginWidgets, starterIds]);

  const placedWidgets = useMemo(() => settlePluginWidgetIds(settings.widgets, pluginWidgets), [pluginWidgets, settings.widgets]);
  const enabledIds = useMemo(() => new Set(placedWidgets.map(widgetIdOf)), [placedWidgets]);
  const placedPlugins = useMemo(() => new Set(placedWidgets.map(pluginIdOf)), [placedWidgets]);
  const supported = status.supported;
  const activeMonitor = matchMonitorKey(settings.monitorKey, monitors.map((item) => item.key)) ?? AUTO_MONITOR_VALUE;

  const monitorOptions = useMemo(() => {
    const list = [{ value: AUTO_MONITOR_VALUE, label: t.monitorAuto }];
    for (const monitor of monitors) {
      const dims = `${monitor.width}×${monitor.height}`;
      const label = monitor.isPrimary
        ? `${monitor.name} (${dims} · ${t.primaryBadge})`
        : `${monitor.name} (${dims})`;
      list.push({ value: monitor.key, label });
    }
    return list;
  }, [monitors, t.monitorAuto, t.primaryBadge]);

  const syncWindow = (next: typeof settings) => {
    if (!supported) return;
    const shouldOpen = next.enabled && next.widgets.length > 0;
    void setDesktopWidgetsEnabled(shouldOpen, next.monitorKey, requestedMonitorKeys(next))
      .then(setStatus)
      .catch(() => undefined);
  };

  const handleToggleEnabled = (enabled: boolean) => {
    const next = save((current) => ({ ...(enabled ? placeStarterWidgets(current, monitors) : current), enabled }));
    syncWindow(next);
  };

  const handleSelectMonitor = (value: string) => {
    const monitorKey = value === AUTO_MONITOR_VALUE ? null : value;
    const next = save((current) => ({ ...current, monitorKey }));
    syncWindow(next);
  };

  const handleToggleWidget = (widgetId: string, checked: boolean, pluginId?: string) => {
    const apply = (displays: DesktopMonitorInfo[]) =>
      syncWindow(save((current) => {
        const settled = { ...current, widgets: settlePluginWidgetIds(current.widgets, pluginWidgets) };
        return toggleDesktopWidget(settled, widgetId, checked, undefined, undefined, pluginId, displays);
      }));
    if (!checked) {
      apply(monitors);
      return;
    }
    if (pluginId && dormant.some((entry) => entry.plugin === pluginId)) {
      void wakePluginClient(pluginId, "desktop");
    }
    void listDesktopWidgetMonitors().catch(() => monitors).then(apply);
  };

  const handleTogglePluginWidget = (widget: PluginDesktopWidgetInfo, checked: boolean) => {
    if (checked || !standsForWholePlugin(widget, externalPluginWidgets)) {
      handleToggleWidget(widget.id, checked, widget.owner);
      return;
    }
    syncWindow(save((current) => ({ ...current, widgets: current.widgets.filter((item) => pluginIdOf(item) !== widget.owner) })));
  };

  const handleResetLayout = () => {
    save((current) => resetDesktopWidgetLayout(current, undefined, undefined, monitors));
    flashReset(true);
  };

  return (
    <div ref={sectionRef} className="desktop-widgets-settings">
      <SettingsGroup
        title={t.title}
        footer={supported && settings.enabled ? <SettingsFootnote text={t.weatherPluginNote} /> : undefined}
      >
        <SettingsToggleRow
          title={t.enableTitle}
          hint={supported ? t.enableDescription : undefined}
          description={supported ? undefined : t.unsupportedNote}
          checked={supported && settings.enabled}
          disabled={!supported}
          onChange={handleToggleEnabled}
        />
        {supported && !settings.enabled && (
          <SettingsRow
            className="desktop-widgets-off-row"
            title={t.offTitle}
            description={t.offDescription}
            indent
            since="off"
            control={(
              <SettingsLinkButton onClick={() => handleToggleEnabled(true)}>
                {t.offEnableAction}
              </SettingsLinkButton>
            )}
          />
        )}
        {supported && settings.enabled && (
          <>
            {monitors.length > 0 && (
              <SettingsRow
                className="desktop-widgets-monitor-row"
                title={t.monitorTitle}
                hint={t.monitorDescription}
                indent
                control={(
                  <SettingsSelect
                    value={activeMonitor}
                    options={monitorOptions}
                    ariaLabel={t.monitorTitle}
                    onChange={handleSelectMonitor}
                  />
                )}
              />
            )}
          <SettingsSliderRow
            title={t.opacityTitle}
            hint={t.opacityDescription}
            indent
            value={settings.opacity}
            min={MIN_DESKTOP_OPACITY}
            max={MAX_DESKTOP_OPACITY}
            step={2}
            format={(value) => `${value}%`}
            defaultValue={DEFAULT_DESKTOP_OPACITY}
            resetLabel={layoutResetLabel}
            onChange={(opacity) => save((current) => ({ ...current, opacity }))}
          />
          <SettingsToggleRow
            title={t.lockTitle}
            hint={t.lockDescription}
            indent
            checked={settings.locked}
            onChange={(locked) => save((current) => ({ ...current, locked }))}
          />
          {starterWidgets.map((widget) => {
            const copy = t.starters[widget.textKey];
            return (
              <SettingsToggleRow
                key={widget.id}
                title={copy.label}
                hint={copy.description}
                indent
                checked={enabledIds.has(widget.id)}
                onChange={(checked) => handleToggleWidget(widget.id, checked)}
              />
            );
          })}
          {externalPluginWidgets.map((widget) => (
            <SettingsToggleRow
              key={widget.id}
              title={widget.name}
              hint={t.pluginWidgetDescription(widget.plugin)}
              indent
              searchable={false}
              checked={standsForWholePlugin(widget, externalPluginWidgets) ? placedPlugins.has(widget.owner) : enabledIds.has(widget.id)}
              onChange={(checked) => handleTogglePluginWidget(widget, checked)}
            />
          ))}
          <SettingsRow
            title={t.resetLayout}
            indent
            control={(
              <SettingsLinkButton onClick={handleResetLayout}>
                {resetFlashed ? t.resetDone : t.resetLayout}
              </SettingsLinkButton>
            )}
          />
          {onOpenDesktopWidgetMarket && (
            <SettingsRow
              title={t.openMarketTitle}
              hint={t.openMarketDescription}
              indent
              control={(
                <SettingsLinkButton onClick={onOpenDesktopWidgetMarket}>
                  {t.openMarketAction}
                </SettingsLinkButton>
              )}
            />
          )}
        </>
      )}
      </SettingsGroup>
    </div>
  );
}

function DesktopFormsWidgetsRow() {
  const text = useTranslation().settings.desktopForms;
  const { settings: widgets, save: saveWidgets } = useDesktopWidgetsSettings();
  return (
    <SettingsToggleRow
      title={text.widgets}
      description={widgets.enabled && widgets.widgets.length === 0 ? text.widgetsEmpty : undefined}
      checked={widgets.enabled}
      onChange={(enabled) => {
        saveWidgets((current) => ({ ...current, enabled }));
        void listDesktopWidgetMonitors().catch(() => []).then((monitors) => {
          const next = saveWidgets((current) => (enabled ? placeStarterWidgets(current, monitors) : current));
          return setDesktopWidgetsEnabled(next.enabled && next.widgets.length > 0, next.monitorKey, requestedMonitorKeys(next));
        }).catch(() => undefined);
      }}
    />
  );
}

let cachedPinSnapshot: DesktopWidgetsPinSnapshot = { enabled: false, pluginIds: [] };

function readPinSnapshot(): DesktopWidgetsPinSnapshot {
  const settings = loadDesktopWidgetsSettings();
  const pluginIds = settings.widgets.map(pluginIdOf);
  if (
    cachedPinSnapshot.enabled === settings.enabled
    && cachedPinSnapshot.pluginIds.length === pluginIds.length
    && cachedPinSnapshot.pluginIds.every((id, index) => id === pluginIds[index])
  ) {
    return cachedPinSnapshot;
  }
  cachedPinSnapshot = { enabled: settings.enabled, pluginIds };
  return cachedPinSnapshot;
}

export function registerDesktopWidgetsSettingsBridge(): () => void {
  return registerDesktopWidgetsBridge({
    owner: OWNER,
    subscribe: (listener) => subscribeDesktopWidgetsSettings(() => listener()),
    snapshot: readPinSnapshot,
    pinPlugin(pluginId) {
      void wakePluginClient(pluginId, "desktop");
      void Promise.all([listDesktopWidgetMonitors().catch(() => []), askPluginDesktopWidgets().catch(() => [])])
        .then(([monitors, registered]) => {
          const current = loadDesktopWidgetsSettings();
          const placed = current.widgets.some((item) => pluginIdOf(item) === pluginId)
            ? { ...current, widgets: settlePluginWidgetIds(current.widgets, registered) }
            : toggleDesktopWidget(current, firstWidgetIdOf(pluginId, registered), true, undefined, undefined, pluginId, monitors);
          const next = saveDesktopWidgetsSettings({ ...placed, enabled: true });
          return setDesktopWidgetsEnabled(true, next.monitorKey, requestedMonitorKeys(next));
        })
        .catch(() => undefined);
    },
  });
}

function DesktopWidgetsBridgeRunner() {
  useLayoutEffect(() => registerDesktopWidgetsSettingsBridge(), []);
  return null;
}

settingsRunners.add({ id: "desktop-widgets.bridge", component: DesktopWidgetsBridgeRunner }, OWNER);

desktopFormRows.add({
  id: "desktopForms.desktopWidgets",
  category: "desktopForms",
  order: 20,
  component: DesktopFormsWidgetsRow,
}, OWNER);

settingsSections<{ onOpenDesktopWidgetMarket?: () => void }, "appearance">().add({
  id: "appearance.desktopWidgets",
  category: "appearance",
  order: 20,
  component: DesktopWidgetsSettingsSection,
}, OWNER);
