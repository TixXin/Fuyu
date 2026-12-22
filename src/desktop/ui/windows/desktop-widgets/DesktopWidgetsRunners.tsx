import { memo, useCallback, useMemo, type Dispatch, type SetStateAction } from "react";
import { openDesktopWidgetIslandPage } from "./api";
import { islandFeaturesFromBuiltins } from "./runnerFeatures";
import type { IslandHost } from "../../features/plugin-kernel/islandHost";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { defineSlot } from "../../features/plugin-kernel/slots";
import { useBuiltinPlugins } from "../../features/plugin-kernel/useBuiltinPlugins";
import type { IslandSettings } from "../../lib/settings/types";
import { openSettingsWindow } from "../settings/api";
import type { IslandRunnerProps } from "../island/IslandRunners";
import { registerBuiltinRunners } from "../island/slots/runnerBuiltins";
import { desktopRunnerIdsFor, desktopRunnerRootsFor } from "../island/slots/runnerManifest";
import type { IslandPage } from "../island/types";

const runnerSlot = defineSlot<IslandRunnerProps>("island.runner/v1");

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

type DesktopWidgetsRunnersProps = {
  widgetIds: readonly string[];
  isLight: boolean;
  accent: string | null;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  covered: boolean;
};

export const DesktopWidgetsRunners = memo(function DesktopWidgetsRunners({
  widgetIds,
  isLight,
  accent,
  settings,
  setSettings,
  covered,
}: DesktopWidgetsRunnersProps) {
  const builtinPlugins = useBuiltinPlugins();
  const features = useMemo(() => islandFeaturesFromBuiltins(builtinPlugins), [builtinPlugins]);
  const neededIds = useMemo(() => desktopRunnerIdsFor(widgetIds), [widgetIds]);
  const neededRoots = useMemo(() => desktopRunnerRootsFor(widgetIds), [widgetIds]);
  if (neededRoots.size > 0) registerBuiltinRunners(neededRoots);

  const openPageInIsland = useCallback((page: IslandPage) => {
    void openDesktopWidgetIslandPage(page).catch(() => undefined);
  }, []);

  const runnerProps = useMemo<IslandRunnerProps>(
    () => ({
      mode: "expanded",
      isTucked: false,
      quiet: true,
      widgetsOnly: true,
      covered,
      ignoreShortcuts: true,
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
      features,
      openIslandPage: openPageInIsland,
      setPage: openPageInIsland,
      isPeeking: false,
      minimizeToEdge: noop,
      openEnabledPage: openPageInIsland,
      collapseIsland: noop,
      tuckIsland: noop,
      revealIsland: noop,
    }),
    [accent, covered, features, isLight, openPageInIsland, setSettings, settings],
  );

  if (neededIds.size === 0) return null;

  return (
    <SlotView
      slot={runnerSlot}
      props={runnerProps}
      select={(items) => items.filter((item) => !item.external && neededIds.has(item.id))}
    />
  );
});
