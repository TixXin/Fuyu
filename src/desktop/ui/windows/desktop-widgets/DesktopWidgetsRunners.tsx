import { memo, useCallback, useEffect, useMemo, type Dispatch, type SetStateAction } from "react";
import { openDesktopWidgetIslandPage } from "../../features/desktop-widgets/api";
import { desktopRunnerRootsFor } from "../../features/plugin-kernel/builtinSlotLoader";
import type { IslandHost } from "../../features/plugin-kernel/islandHost";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { defineSlot } from "../../features/plugin-kernel/slots";
import type { IslandSettings } from "../../lib/settings/types";
import { openSettingsWindow } from "../settings/api";
import type { IslandFeatures } from "../island/features";
import type { IslandRunnerProps } from "../island/IslandRunners";
import { ensureFeatureRunners, registerBuiltinRunners } from "../island/slots/runnerBuiltins";
import type { IslandPage } from "../island/types";

const runnerSlot = defineSlot<IslandRunnerProps>("island.runner/v1");

const WIDGET_TO_RUNNERS: Readonly<Record<string, readonly string[]>> = {
  todos: ["todos.runner"],
  "next-meeting": ["calendar.runner"],
  "month-calendar": ["calendar.runner"],
  timer: ["timer.island"],
  stopwatch: ["timer.island"],
};

const noopUnlisten = async () => () => undefined;
const noopAsync = async () => undefined;
const noopTakeFocus = async () => false;
const noop = () => undefined;

const DESKTOP_WIDGETS_HOST: IslandHost = {
  listenHover: noopUnlisten,
  listenOutsideClick: noopUnlisten,
  setOutsideClickWatch: noopAsync,
  listenBannerHover: noopUnlisten,
  setBannerRect: noopAsync,
};

const DEMO_OFF = { active: false, startedAt: 0 };

const DEFAULT_FEATURES: IslandFeatures = {
  todo: true,
  music: false,
  calendar: true,
  shelf: false,
  clipboard: false,
  clipboardScreenshots: false,
  screenshots: false,
  timer: true,
  translation: false,
  qq: false,
  wechat: false,
  qqMail: false,
  agents: false,
};

const PAGE_TO_TRAY_NAME: Readonly<Record<string, string>> = {
  todo: "todo",
  calendar: "calendar",
  notes: "notes",
  shelf: "file-shelf",
  agents: "agent",
};

type DesktopWidgetsRunnersProps = {
  widgetIds: readonly string[];
  isLight: boolean;
  accent: string | null;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
};

export const DesktopWidgetsRunners = memo(function DesktopWidgetsRunners({
  widgetIds,
  isLight,
  accent,
  settings,
  setSettings,
}: DesktopWidgetsRunnersProps) {
  const neededIds = useMemo(() => {
    const ids = new Set<string>();
    for (const widgetId of widgetIds) {
      const runners = WIDGET_TO_RUNNERS[widgetId];
      if (!runners) continue;
      for (const runnerId of runners) ids.add(runnerId);
    }
    return ids;
  }, [widgetIds]);

  const openPageInIsland = useCallback((page: IslandPage) => {
    const mapped = PAGE_TO_TRAY_NAME[page] ?? page;
    void openDesktopWidgetIslandPage(mapped).catch(() => undefined);
  }, []);

  const runnerProps = useMemo<IslandRunnerProps>(
    () => ({
      mode: "expanded",
      isTucked: false,
      quiet: true,
      barText: false,
      demo: DEMO_OFF,
      background: isLight ? "#f6f8fd" : "#0c0d12",
      accent,
      page: "todo",
      settings,
      setSettings,
      openSettings: openSettingsWindow,
      takeClickFocus: noopTakeFocus,
      host: DESKTOP_WIDGETS_HOST,
      features: DEFAULT_FEATURES,
      openIslandPage: openPageInIsland,
      setPage: openPageInIsland,
      isPeeking: false,
      minimizeToEdge: noop,
      openEnabledPage: openPageInIsland,
      collapseIsland: noop,
      tuckIsland: noop,
      revealIsland: noop,
    }),
    [accent, isLight, openPageInIsland, setSettings, settings],
  );

  const neededRoots = useMemo(() => desktopRunnerRootsFor(widgetIds), [widgetIds]);

  useEffect(() => {
    if (neededRoots.size === 0) return;
    registerBuiltinRunners(neededRoots);
    void ensureFeatureRunners(neededRoots);
  }, [neededRoots]);

  if (neededIds.size === 0) return null;

  return (
    <SlotView
      slot={runnerSlot}
      props={runnerProps}
      select={(items) => items.filter((item) => !item.external && neededIds.has(item.id))}
    />
  );
});
