import { createLazySlotComponent, createWatchedBuiltinLoader } from "../../../features/plugin-kernel/LazyBuiltinSlot";
import { builtinPlugins, builtinSwitchesSettled } from "../../../features/plugin-kernel/builtinSwitches";
import { ACTIVITIES_OWNER } from "../../../features/plugin-kernel/plugin/activitiesState";
import { ACTIVITY_NOTICE } from "../../../features/plugin-kernel/plugin/activityContributions";
import { defineSlot, type IslandNoticeMeta } from "../../../features/plugin-kernel/slots";
import { fuyuPanel, loadCustomPanels } from "../../../lib/settings/customPanels";
import "../IslandSummary.css";
import "./pageBuiltins";
import { ensureWidgetsForIds } from "./widgetBuiltins";
import { registerBuiltinRunners } from "./runnerBuiltins";
import { islandLoader, lineLoader, overlayLoader, runnerLoader, sideLoader } from "./pluginFiles";

const noticeSlot = defineSlot<object, IslandNoticeMeta<object>>("island.notice/v1");
const EmptyNoticeActions = () => null;

let noticeOrderRegistered = false;

function registerTiedNoticeOrder(): void {
  if (noticeOrderRegistered) return;
  noticeOrderRegistered = true;
  const tiedNotices: readonly { id: string; order: number; root: string; owner: string }[] = [
    { id: ACTIVITY_NOTICE, order: 40, root: "plugin-kernel", owner: ACTIVITIES_OWNER },
    { id: "screenshot", order: 40, root: "screenshot", owner: "screenshot" },
  ];
  for (const notice of tiedNotices) {
    const LazyNotice = createLazySlotComponent(
      notice.owner,
      () => islandLoader.loadRoot(notice.root, builtinPlugins(), builtinSwitchesSettled()),
      { isLoaded: () => islandLoader.hasLoaded(notice.root) },
    );
    noticeSlot.add({ id: notice.id, order: notice.order, component: LazyNotice, actions: EmptyNoticeActions }, notice.owner);
  }
}

registerBuiltinRunners();
registerTiedNoticeOrder();

const islandWatcher = createWatchedBuiltinLoader([islandLoader, runnerLoader, lineLoader, overlayLoader, sideLoader]);

export function ensureIslandBuiltins(options?: { useCacheBeforeReady?: boolean }): Promise<void> {
  return islandWatcher.ensure(options);
}

export function prewarmHomePanelWidgets(): Promise<void> {
  const ids = fuyuPanel(loadCustomPanels()).items.map((item) => item.widget);
  return ensureWidgetsForIds(ids);
}
