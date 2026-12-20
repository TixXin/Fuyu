import type { ReactNode } from "react";
import { ArrowUpRight, Blocks, Check, Layers, Monitor, MousePointer, Power, ShieldOff, Sparkles } from "lucide-react";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { hasSlotComponent } from "../../features/plugin-kernel/externalSlotProps";
import { defineSlot, type IslandNoticeMeta } from "../../features/plugin-kernel/slots";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import type { IslandSummaryGrow } from "../../features/plugin-kernel/islandContributions";
import { useIslandContributed } from "../../features/plugin-kernel/useIslandContributions";
import { useTranslation } from "../../i18n";
import { openSettingsWindow } from "../settings/api";
import { FirstHintActions, FirstHintNotice } from "./first-hints/FirstHintNotice";
import type { FirstHintsController } from "./first-hints/useFirstHints";
import type { IslandLayerNoticeController } from "./useIslandLayerNotice";
import { usePointerMonitorNotice, type PointerMonitorNoticeController } from "./usePointerMonitorNotice";
import type { SpaceNoticeController } from "./useSpaceSwitch";
import type { EmptyGreetingNoticeController } from "./useFirstRunGuide";
import type { V2UpgradeNoticeController } from "./useV2UpgradeNotice";
import { QUIT_GUARD_NOTICE_ID } from "./useIslandQuitNotice";
import "./slots/builtins";

export type IslandNotice = {
  id: string;
  content: ReactNode;
  actions: ReactNode;
  measure?: string | null;
  grow?: IslandSummaryGrow | null;
};

type NoticeSources = {
  firstHints: FirstHintsController;
  emptyGreeting?: EmptyGreetingNoticeController;
  v2Upgrade?: V2UpgradeNoticeController;
  layer?: IslandLayerNoticeController;
  space?: SpaceNoticeController;
  pointerMonitor?: PointerMonitorNoticeController;
};

const noticeSlot = defineSlot<NoticeSources, IslandNoticeMeta<NoticeSources>>("island.notice/v1");

function QuitGuardContent() {
  const hint = useTranslation().common.quitConfirmHint;
  return (
    <span className="first-hint" role="status" aria-live="polite">
      <Power className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{hint}</span>
    </span>
  );
}

function LayerContent({ layer }: NoticeSources) {
  if (!layer?.text) return null;
  return (
    <span className="first-hint" role="status">
      <Layers className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{layer.text}</span>
    </span>
  );
}

function SpaceContent({ space }: NoticeSources) {
  if (!space?.text) return null;
  return (
    <span className="first-hint" role="status">
      <Monitor className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{space.text}</span>
    </span>
  );
}

function NoButtons() {
  return null;
}

function V2UpgradeContent({ v2Upgrade }: NoticeSources) {
  if (!v2Upgrade?.text) return null;
  return (
    <span className="first-hint" role="status" onPointerEnter={v2Upgrade.hold} onPointerLeave={v2Upgrade.release}>
      <Blocks className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{v2Upgrade.text}</span>
    </span>
  );
}

function V2UpgradeButtons({ v2Upgrade }: NoticeSources) {
  const copy = useTranslation().island.v2Migration;
  if (!v2Upgrade?.active) return null;
  const stop = (run: () => void) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    run();
  };
  return (
    <span className="first-hint__actions" onPointerEnter={v2Upgrade.hold} onPointerLeave={v2Upgrade.release}>
      <button
        className="first-hint__action"
        type="button"
        aria-label={copy.viewGuide}
        title={copy.viewGuide}
        onClick={stop(() => {
          v2Upgrade.acknowledge();
          openSettingsWindow("pluginsV3");
        })}
      >
        <ArrowUpRight size={13} strokeWidth={2} aria-hidden="true" />
      </button>
      <button
        className="first-hint__action"
        type="button"
        aria-label={copy.gotIt}
        title={copy.gotIt}
        onClick={stop(v2Upgrade.acknowledge)}
      >
        <Check size={13} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}

function PointerMonitorContent({ pointerMonitor }: NoticeSources) {
  if (!pointerMonitor?.text) return null;
  return (
    <span className="first-hint" role="status" aria-live="polite" data-pointer-monitor-active="true">
      <MousePointer className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{pointerMonitor.text}</span>
    </span>
  );
}

function PointerMonitorButtons({ pointerMonitor }: NoticeSources) {
  const copy = useTranslation().island.pointerMonitor;
  if (!pointerMonitor?.active) return null;
  const stop = (run: () => void) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    run();
  };
  return (
    <span className="first-hint__actions">
      <button
        className="first-hint__action"
        type="button"
        data-action="open-pointer-settings"
        aria-label={copy.openSettingsAria}
        title={copy.openSettingsAria}
        onClick={stop(() => openSettingsWindow("pluginsV3"))}
      >
        <ArrowUpRight size={13} strokeWidth={2} aria-hidden="true" />
      </button>
      <button
        className="first-hint__action"
        type="button"
        data-action="stop-pointer-monitor"
        aria-label={copy.stopAria}
        title={copy.stopAria}
        onClick={stop(pointerMonitor.stopAll)}
      >
        <ShieldOff size={13} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}

function EmptyGreetingContent({ emptyGreeting }: NoticeSources) {
  if (!emptyGreeting?.text) return null;
  return (
    <span className="first-hint" role="status" aria-live="polite" data-empty-island-greeting>
      <Sparkles className="first-hint__icon" size={14} strokeWidth={2} aria-hidden="true" />
      <span className="first-hint__text">{emptyGreeting.text}</span>
    </span>
  );
}

function EmptyGreetingButtons({ emptyGreeting }: NoticeSources) {
  const copy = useTranslation().island.emptyGreeting;
  if (!emptyGreeting?.active) return null;
  const stop = (run: () => void) => (event: { stopPropagation: () => void }) => {
    event.stopPropagation();
    run();
  };
  return (
    <span className="first-hint__actions">
      <button
        className="first-hint__action"
        type="button"
        data-action="empty-greeting-open-guide"
        aria-label={copy.openGuide}
        title={copy.openGuide}
        onClick={stop(emptyGreeting.openGuide)}
      >
        <ArrowUpRight size={13} strokeWidth={2} aria-hidden="true" />
      </button>
      <button
        className="first-hint__action"
        type="button"
        data-action="empty-greeting-dismiss"
        aria-label={copy.gotIt}
        title={copy.gotIt}
        onClick={stop(emptyGreeting.dismiss)}
      >
        <Check size={13} strokeWidth={2} aria-hidden="true" />
      </button>
    </span>
  );
}

function FirstHintContent({ firstHints }: NoticeSources) {
  return <FirstHintNotice key={firstHints.current?.id} hints={firstHints} />;
}

function FirstHintButtons({ firstHints }: NoticeSources) {
  return <FirstHintActions hints={firstHints} onAction={(action) => openSettingsWindow(action.kind === "connectTools" ? "agentConnect" : action.section)} />;
}

noticeSlot.add({ id: QUIT_GUARD_NOTICE_ID, order: 5, component: QuitGuardContent, actions: NoButtons });
noticeSlot.add({ id: "pointer-monitor-active", order: 20, active: ({ pointerMonitor }) => Boolean(pointerMonitor?.active), component: PointerMonitorContent, actions: PointerMonitorButtons });
noticeSlot.add({ id: "island-layer", order: 60, active: ({ layer }) => Boolean(layer?.active), component: LayerContent, actions: NoButtons });
noticeSlot.add({ id: "island-space", order: 62, active: ({ space }) => Boolean(space?.active), component: SpaceContent, actions: NoButtons });
noticeSlot.add({ id: "v2-plugin-migration", order: 65, active: ({ v2Upgrade }) => Boolean(v2Upgrade?.active), component: V2UpgradeContent, actions: V2UpgradeButtons });
noticeSlot.add({ id: "onboarding-greeting", order: 68, active: ({ emptyGreeting }) => Boolean(emptyGreeting?.active), component: EmptyGreetingContent, actions: EmptyGreetingButtons });
noticeSlot.add({ id: "first-hints", order: 70, active: ({ firstHints }) => Boolean(firstHints.current), component: FirstHintContent, actions: FirstHintButtons });

export function hasNoticeActions(entry: { actions?: unknown } | null | undefined): boolean {
  return hasSlotComponent(entry?.actions);
}

export function useIslandNotice(sources: NoticeSources): IslandNotice | null {
  const pointerMonitor = usePointerMonitorNotice();
  const mergedSources = sources.pointerMonitor ? sources : { ...sources, pointerMonitor };
  const entries = useSlotEntries(noticeSlot);
  const { notices } = useIslandContributed();
  const entry = entries.find((item) => notices.has(item.id) || item.active?.(mergedSources));
  if (!entry) return null;
  const contributed = notices.get(entry.id);
  return {
    id: entry.id,
    content: <SlotView slot={noticeSlot} props={mergedSources} select={() => [entry]} />,
    actions: hasNoticeActions(entry)
      ? <SlotView slot={noticeSlot} props={mergedSources} select={() => [{ ...entry, component: entry.actions }]} />
      : null,
    measure: contributed?.measure ?? null,
    grow: contributed?.grow ?? null,
  };
}
