import { lazy } from "react";
import { Zap } from "lucide-react";
import { CustomPageIcon } from "../../../components/page-icons/CustomPageIcon";
import { defineSlot, type IslandNoticeMeta, type IslandPageMeta, type SideDockActionMeta, type SideDockActionProps } from "../../plugin-kernel/slots";
import { ActionNotice, ActionNoticeActions } from "../island/ActionNotice";
import { currentMirror, currentPicks, subscribePicks } from "../island/picksStore.ts";
import { iconOf, titleOf } from "../island/runModel.ts";
import { startFromElsewhere } from "../island/useActionRuns.ts";
import { actionsIsland, type ActionsIslandStore } from "./islandState";
import { OWNER } from "./owner.ts";
import { islandPage } from "./page.ts";

const ActionsPage = lazy(() => import("./ActionsPage").then((m) => ({ default: m.ActionsPage })));

const pageSlot = defineSlot<{ mode: string; page: string }, IslandPageMeta<Readonly<Record<string, unknown>>>>("island.page/v1");
const noticeSlot = defineSlot<object, IslandNoticeMeta<object>>("island.notice/v1");
const dockSlot = defineSlot<SideDockActionProps, SideDockActionMeta>("side-dock.action/v1");

function noticeProps(island: ActionsIslandStore) {
  return {
    running: island.running,
    card: island.card,
    onOpen: island.openPage,
    onCancel: island.cancel,
    onClose: island.dismissCard,
    onSettings: island.openSettings,
    hold: island.holdCard,
    release: island.releaseCard,
  };
}

function NoticeContent() {
  const island = actionsIsland.use();
  return island ? <ActionNotice {...noticeProps(island)} /> : null;
}

function NoticeButtons() {
  const island = actionsIsland.use();
  return island ? <ActionNoticeActions {...noticeProps(island)} /> : null;
}

pageSlot.add({ ...islandPage, component: ActionsPage }, OWNER);
noticeSlot.add({ id: "actions.run", order: 35, component: NoticeContent, actions: NoticeButtons }, OWNER);

export function runPicked(id: string) {
  const island = actionsIsland.get();
  if (island) island.start(id);
  else startFromElsewhere(id);
}

const dockOffs: (() => void)[] = [];
let dockShape = "";

function syncDock() {
  const mirror = currentMirror();
  const docs = currentPicks().dock.map((id) => mirror.find((item) => item.id === id)).filter((item) => item !== undefined);
  const shape = JSON.stringify(docs.map(({ id, doc }) => [id, doc.title ?? null, doc.icon ?? null]));
  if (shape === dockShape) return;
  dockShape = shape;
  for (const off of dockOffs.splice(0)) off();
  docs.forEach(({ id, doc }, index) => {
    const icon = iconOf(doc) ?? "";
    const Icon = ({ size, strokeWidth }: SideDockActionProps) => <CustomPageIcon value={icon} fallback={Zap} size={size} strokeWidth={strokeWidth} />;
    dockOffs.push(dockSlot.add({
      id: `action:${id}`,
      order: 500 + index,
      label: { "zh-CN": titleOf(doc, "zh-CN", id), en: titleOf(doc, "en", id) },
      component: Icon,
      run: () => runPicked(id),
    }, OWNER));
  });
}

syncDock();
subscribePicks(syncDock);
