import { Suspense, useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "../../i18n";
import { selectIslandPageEntries } from "../../features/plugin-kernel/islandPageRequest";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { useSlotEntries } from "../../features/plugin-kernel/useSlotEntries";
import type { IslandSettings } from "../../lib/settings/types";
import { useReducedMotion } from "../../lib/theme/useReducedMotion";
import type { useIslandFeatures } from "./useIslandFeatures";
import type { useIslandNavigation } from "./useIslandNavigation";
import { openSettingsWindow } from "../settings/api";
import { useIslandShellPreparing, useIslandShellPrewarmed } from "./IslandShell";
import { getTodoScrollStartRows } from "./layout";
import { islandPageSize } from "./pageSize";
import {
  finishCloseHold,
  finishDeferredOpen,
  initialPanelAwakeState,
  isPanelAwake,
  KEEP_WARM_AFTER_CLOSE_MS,
  syncPanelAwakeState,
} from "./panelAwake";
import { FUYU_PAGE_ID } from "../../lib/settings/customPanels";
import { pageSlot } from "./slots/pageSlot";
import { prewarmHomePanelWidgets } from "./slots/builtins";
import { useFollowDisplayRate } from "./useFollowDisplayRate";

export type IslandPagesProps = {
  page: ReturnType<typeof useIslandNavigation>["page"];
  mode: ReturnType<typeof useIslandNavigation>["mode"];
  settings: IslandSettings;
  features: ReturnType<typeof useIslandFeatures>["features"];
};

export type IslandPageProps = IslandPagesProps & {
  onOpenSettings: typeof openSettingsWindow;
  todoScrollStartRows: number;
  extraView?: { label: string; content: ReactNode };
  embedded?: boolean;
};

function usePanelAwake(
  isExpanded: boolean,
  isPreparing: boolean,
  isPrewarmed: boolean,
  deferColdOpen: boolean,
  closeHoldMs: number,
): boolean {
  const input = { isExpanded, isPreparing, isPrewarmed, deferColdOpen, closeHoldMs };
  const [state, setState] = useState(() => initialPanelAwakeState(input));
  const synced = syncPanelAwakeState(state, input);
  if (synced !== state) {
    setState(synced);
  }

  useEffect(() => {
    if (!synced.deferringOpen) return;
    const frame = window.requestAnimationFrame(() => {
      setState((current) => finishDeferredOpen(current));
    });
    return () => window.cancelAnimationFrame(frame);
  }, [synced.deferringOpen]);

  useEffect(() => {
    if (!synced.closing || isExpanded || closeHoldMs <= 0) return;
    const timer = window.setTimeout(() => {
      setState((current) => finishCloseHold(current, { isPreparing, isPrewarmed }));
    }, closeHoldMs);
    return () => window.clearTimeout(timer);
  }, [synced.closing, isExpanded, closeHoldMs, isPreparing, isPrewarmed]);

  return isPanelAwake(synced, input);
}

export function IslandPages(props: IslandPagesProps): ReactNode {
  const { page, mode, features, settings } = props;
  const t = useTranslation();
  const entries = useSlotEntries(pageSlot);
  const reducedMotion = useReducedMotion();
  const isPreparing = useIslandShellPreparing();
  const isPrewarmed = useIslandShellPrewarmed();
  const deferColdOpen = !reducedMotion && settings.islandMotion !== "none";
  const awake = usePanelAwake(
    mode === "expanded",
    isPreparing,
    isPrewarmed,
    deferColdOpen,
    KEEP_WARM_AFTER_CLOSE_MS,
  );
  useFollowDisplayRate(mode === "expanded" || isPrewarmed);
  useEffect(() => {
    if (awake && page === FUYU_PAGE_ID) void prewarmHomePanelWidgets();
  }, [awake, page]);
  if (!awake) return null;
  const pageProps: IslandPageProps = {
    ...props,
    onOpenSettings: openSettingsWindow,
    todoScrollStartRows: getTodoScrollStartRows(islandPageSize(settings, "todo").height),
  };
  const folded = entries.find((entry) => entry.fold?.into === page && entry.fold.when(features));
  if (folded?.fold) {
    const Folded = folded.component;
    pageProps.extraView = {
      label: folded.fold.label(t),
      content: (
        <Suspense fallback={null}>
          <Folded {...pageProps} embedded />
        </Suspense>
      ),
    };
  }
  return (
    <Suspense fallback={null}>
      <SlotView slot={pageSlot} props={pageProps} select={(items) => selectIslandPageEntries(items, page)} />
    </Suspense>
  );
}
