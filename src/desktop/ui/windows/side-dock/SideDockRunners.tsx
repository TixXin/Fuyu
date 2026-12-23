import { memo, useEffect, useMemo, type Dispatch, type SetStateAction } from "react";
import type { IslandHost } from "../../features/plugin-kernel/islandHost";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { defineSlot } from "../../features/plugin-kernel/slots";
import { useWindowPowerMode } from "../../lib/refresh-scheduler/usePowerMode";
import { fuyuPanel } from "../../lib/settings/customPanels";
import type { IslandSettings } from "../../lib/settings/types";
import { useCustomPanels } from "../../lib/settings/useCustomPanels";
import { openSettingsWindow } from "../settings/api";
import type { IslandFeatures } from "../island/features";
import type { IslandRunnerProps } from "../island/IslandRunners";
import { ensureFeatureRunners, registerBuiltinRunners } from "../island/slots/runnerBuiltins";
import { ensureWidgetsForIds } from "../island/slots/widgetBuiltins";
import {
  desktopRunnerIdsFor,
  desktopRunnerRootsFor,
  sideDockRunnerIdsFor,
  sideDockRunnerRootsFor,
} from "../island/slots/runnerManifest";
import type { IslandPage } from "../island/types";

const runnerSlot = defineSlot<IslandRunnerProps>("island.runner/v1");

const noopUnlisten = async () => () => undefined;
const noopAsync = async () => undefined;
const noopTakeFocus = async () => false;

const SIDE_DOCK_HOST: IslandHost = {
  listenHover: noopUnlisten,
  listenOutsideClick: noopUnlisten,
  setOutsideClickWatch: noopAsync,
  listenBannerHover: noopUnlisten,
  setBannerRect: noopAsync,
};

const DEMO_OFF = { active: false, startedAt: 0 };

type SideDockRunnersProps = {
  pageIds: readonly string[];
  activePage: IslandPage;
  expanded: boolean;
  isLight: boolean;
  accent: string | null;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  features: IslandFeatures;
  dragDropShelf: boolean;
  onOpenPage: (page: IslandPage) => void;
  onSelectPage: (page: IslandPage) => void;
  onCollapse: () => void;
  onReveal: () => void;
};

export const SideDockRunners = memo(function SideDockRunners({
  pageIds,
  activePage,
  expanded,
  isLight,
  accent,
  settings,
  setSettings,
  features,
  dragDropShelf,
  onOpenPage,
  onSelectPage,
  onCollapse,
  onReveal,
}: SideDockRunnersProps) {
  useWindowPowerMode(settings.powerMode, expanded);
  const { panels } = useCustomPanels();
  const hasCustomPanel = useMemo(() => pageIds.some((id) => id.startsWith("panel:")), [pageIds]);
  const panelWidgetIds = useMemo(
    () => (hasCustomPanel ? fuyuPanel(panels).items.map((item) => item.widget) : []),
    [hasCustomPanel, panels],
  );

  const neededIds = useMemo(() => {
    const ids = sideDockRunnerIdsFor(pageIds, Boolean(features.clipboardScreenshots));
    for (const id of desktopRunnerIdsFor(panelWidgetIds)) ids.add(id);
    return ids;
  }, [features.clipboardScreenshots, pageIds, panelWidgetIds]);
  const neededRoots = useMemo(() => {
    const roots = sideDockRunnerRootsFor(pageIds, Boolean(features.clipboardScreenshots));
    for (const root of desktopRunnerRootsFor(panelWidgetIds)) roots.add(root);
    return roots;
  }, [features.clipboardScreenshots, pageIds, panelWidgetIds]);

  useEffect(() => {
    if (expanded && activePage.startsWith("panel:") && panelWidgetIds.length > 0) {
      void ensureWidgetsForIds(panelWidgetIds);
    }
  }, [activePage, expanded, panelWidgetIds]);

  useEffect(() => {
    if (neededRoots.size === 0) return;
    registerBuiltinRunners(neededRoots);
    void ensureFeatureRunners(neededRoots);
  }, [neededRoots]);

  const effectiveSettings = useMemo<IslandSettings>(
    () => (settings.shelfExpandOnDrop === dragDropShelf ? settings : { ...settings, shelfExpandOnDrop: dragDropShelf }),
    [dragDropShelf, settings],
  );

  const runnerProps = useMemo<IslandRunnerProps>(
    () => ({
      mode: expanded ? "expanded" : "collapsed",
      barMode: "expanded",
      isTucked: false,
      quiet: true,
      ignoreShortcuts: !pageIds.includes("clipboard"),
      barText: false,
      demo: DEMO_OFF,
      background: isLight ? "#f6f8fd" : "#0c0d12",
      accent,
      page: activePage,
      settings: effectiveSettings,
      setSettings,
      openSettings: openSettingsWindow,
      takeClickFocus: noopTakeFocus,
      host: SIDE_DOCK_HOST,
      features,
      openIslandPage: onOpenPage,
      setPage: onSelectPage,
      isPeeking: false,
      minimizeToEdge: onCollapse,
      openEnabledPage: onOpenPage,
      collapseIsland: onCollapse,
      tuckIsland: onCollapse,
      revealIsland: onReveal,
    }),
    [accent, activePage, effectiveSettings, expanded, features, isLight, onCollapse, onOpenPage, onReveal, onSelectPage, pageIds, setSettings],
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
