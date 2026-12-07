import { useEffect, useMemo, useState } from "react";
import { SettingsFootnote } from "../../../components/settings/SettingsFootnote";
import { SettingsGroup } from "../../../components/settings/SettingsGroup";
import { SettingsLinkButton } from "../../../components/settings/SettingsLinkButton";
import { SettingsRow } from "../../../components/settings/SettingsRow";
import { SettingsSelect } from "../../../components/settings/SettingsSelect";
import { SettingsSliderRow } from "../../../components/settings/SettingsSliderRow";
import { SettingsToggleRow } from "../../../components/settings/SettingsToggleRow";
import { useFlash } from "../../../components/settings/useFlash";
import { useTranslation } from "../../../i18n";
import { isMacOS } from "../../../lib/platform";
import { settingsSections } from "../../plugin-kernel/settingsSlots";
import { getDesktopWidgetsStatus, listDesktopWidgetMonitors, setDesktopWidgetsEnabled } from "../api";
import {
  DEFAULT_DESKTOP_OPACITY,
  MAX_DESKTOP_OPACITY,
  MIN_DESKTOP_OPACITY,
  resetDesktopWidgetLayout,
  toggleDesktopWidget,
} from "../layout";
import { useDesktopWidgetsSettings } from "../storage";
import {
  STARTER_DESKTOP_WIDGETS,
  type DesktopMonitorInfo,
  type DesktopWidgetsStatus,
} from "../types";
import "./settings.css";

const AUTO_MONITOR_VALUE = "__auto__";

function DesktopWidgetsSettingsSection() {
  const t = useTranslation().desktopWidgets;
  const layoutResetLabel = useTranslation().settings.layout.resetToDefault;
  const { settings, save } = useDesktopWidgetsSettings();
  const [status, setStatus] = useState<DesktopWidgetsStatus>({
    supported: !isMacOS,
    open: false,
    visible: false,
    suspended: false,
    monitorKey: null,
    platform: isMacOS ? "macos" : "windows",
  });
  const [monitors, setMonitors] = useState<DesktopMonitorInfo[]>([]);
  const [resetFlashed, flashReset] = useFlash<boolean>();

  useEffect(() => {
    let alive = true;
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
    return () => {
      alive = false;
    };
  }, []);

  const enabledIds = useMemo(() => new Set(settings.widgets.map((item) => item.id)), [settings.widgets]);
  const supported = status.supported && !isMacOS;
  const activeMonitor = settings.monitorKey && monitors.some((item) => item.key === settings.monitorKey)
    ? settings.monitorKey
    : AUTO_MONITOR_VALUE;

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

  const syncWindow = (enabled: boolean, monitorKey: string | null, widgetCount: number) => {
    if (!supported) return;
    const shouldOpen = enabled && widgetCount > 0;
    void setDesktopWidgetsEnabled(shouldOpen, monitorKey)
      .then(setStatus)
      .catch(() => undefined);
  };

  const handleToggleEnabled = (enabled: boolean) => {
    const next = save((current) => ({ ...current, enabled }));
    syncWindow(next.enabled, next.monitorKey, next.widgets.length);
  };

  const handleSelectMonitor = (value: string) => {
    const monitorKey = value === AUTO_MONITOR_VALUE ? null : value;
    const next = save((current) => ({ ...current, monitorKey }));
    syncWindow(next.enabled, next.monitorKey, next.widgets.length);
  };

  const handleToggleWidget = (widgetId: string, checked: boolean) => {
    const next = save((current) => toggleDesktopWidget(current, widgetId, checked));
    syncWindow(next.enabled, next.monitorKey, next.widgets.length);
  };

  const handleResetLayout = () => {
    save((current) => resetDesktopWidgetLayout(current));
    flashReset(true);
  };

  return (
    <div className="desktop-widgets-settings">
      <SettingsGroup
        title={t.title}
        footer={supported && settings.enabled ? <SettingsFootnote text={t.weatherPluginNote} /> : undefined}
      >
        <SettingsToggleRow
          title={t.enableTitle}
          description={supported ? t.enableDescription : t.unsupportedNote}
          checked={supported && settings.enabled}
          disabled={!supported}
          onChange={handleToggleEnabled}
        />
        {supported && settings.enabled && (
          <>
            {monitors.length > 0 && (
              <SettingsRow
                className="desktop-widgets-monitor-row"
                title={t.monitorTitle}
                description={t.monitorDescription}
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
            description={t.opacityDescription}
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
            description={t.lockDescription}
            indent
            checked={settings.locked}
            onChange={(locked) => save((current) => ({ ...current, locked }))}
          />
          {STARTER_DESKTOP_WIDGETS.map((widget) => {
            const copy = t.starters[widget.textKey];
            return (
              <SettingsToggleRow
                key={widget.id}
                title={copy.label}
                description={copy.description}
                indent
                checked={enabledIds.has(widget.id)}
                onChange={(checked) => handleToggleWidget(widget.id, checked)}
              />
            );
          })}
          <SettingsRow
            title={t.resetLayout}
            indent
            control={(
              <SettingsLinkButton onClick={handleResetLayout}>
                {resetFlashed ? t.resetDone : t.resetLayout}
              </SettingsLinkButton>
            )}
          />
        </>
      )}
      </SettingsGroup>
    </div>
  );
}

settingsSections<object, "appearance">().add({
  id: "appearance.desktopWidgets",
  category: "appearance",
  order: 20,
  component: DesktopWidgetsSettingsSection,
});
