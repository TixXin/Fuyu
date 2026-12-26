import { memo, useCallback, useEffect, useRef } from "react";
import type { Dispatch, SetStateAction } from "react";
import type { IslandHost } from "../../features/plugin-kernel/islandHost";
import { SlotView } from "../../features/plugin-kernel/SlotView";
import { defineSlot } from "../../features/plugin-kernel/slots";
import { useIslandDropGateway } from "../../features/plugin-kernel/useIslandDropGateway";
import { useNoticePause } from "../../lib/notice-pause/useNoticePause";
import { effectivePageDockZone } from "../../lib/settings/islandPages";
import type { IslandSettings } from "../../lib/settings/types";
import type { openSettingsWindow } from "../settings/api";
import type { takeIslandClickFocus } from "./api";
import { openIslandPageWithFocus } from "./clickFocus";
import type { IslandFeatures } from "./features";
import type { IslandMode, IslandPage } from "./types";
import { QuitGuardToast } from "../../components/quit-guard/QuitGuardToast";
import { useCustomPanelPages } from "./custom-panels/useCustomPanelPages";
import { useIslandQuitNotice } from "./useIslandQuitNotice";
import { usePluginIslandControl } from "./usePluginIslandControl";
import { usePluginIslandRequests } from "./usePluginIslandRequests";
import { showIfHidden } from "./showIfHidden";
import { usePluginSpotlightRequests } from "./usePluginSpotlight";
import { useTrayMenuCommands } from "./useTrayMenuCommands";
import { useTrayMenuOpenPage } from "./useTrayMenuOpenPage";
import "./slots/builtins";

export type IslandRunnerProps = {
  mode: IslandMode;
  barMode?: IslandMode;
  isTucked: boolean;
  quiet: boolean;
  onTaskbar?: boolean;
  barText: boolean;
  demo: { active: boolean; startedAt: number };
  background: string;
  accent: string | null;
  page: IslandPage;
  settings: IslandSettings;
  setSettings: Dispatch<SetStateAction<IslandSettings>>;
  openSettings: typeof openSettingsWindow;
  takeClickFocus: typeof takeIslandClickFocus;
  host: IslandHost;
  features: IslandFeatures;
  openIslandPage: (page: IslandPage) => void;
  openExternalPage?: (page: IslandPage) => void;
  widgetsOnly?: boolean;
  ignoreShortcuts?: boolean;
  covered?: boolean;
  setPage: (page: IslandPage) => void;
  isPeeking: boolean;
  minimizeToEdge: () => void;
  openEnabledPage: (page: IslandPage) => void;
  collapseIsland: () => void;
  tuckIsland: () => void;
  revealIsland: () => void;
};

type BaseRunnerProps = Omit<IslandRunnerProps, "page">;

const runnerSlot = defineSlot<IslandRunnerProps>("island.runner/v1");

const MATCHED_PAGE_RUNNERS: Readonly<Record<string, IslandPage>> = {
  "agent-status.runner": "agents",
  "clipboard.runner": "clipboard",
  "media.runner": "music",
  "messages.runner": "qq",
  "todos.runner": "todo",
  "translation.wiring": "translation",
};

const NO_DOCKS = { left: false, right: false };

const MATCHED_PAGE_RUNNER_ENTRIES = Object.entries(MATCHED_PAGE_RUNNERS) as [string, IslandPage][];
const LIVE_PAGE_RUNNER_IDS = new Set(["file-shelf.runner", "plugin-kernel.surface"]);

const BackgroundRunners = memo(function BackgroundRunners(props: BaseRunnerProps) {
  return (
    <SlotView
      slot={runnerSlot}
      props={{ ...props, page: "todo" }}
      select={(items) =>
        items.filter(
          (item) => !item.external && !(item.id in MATCHED_PAGE_RUNNERS) && !LIVE_PAGE_RUNNER_IDS.has(item.id),
        )
      }
    />
  );
});

const MatchedPageRunner = memo(function MatchedPageRunner({
  runnerId,
  targetPage,
  active,
  ...base
}: BaseRunnerProps & { runnerId: string; targetPage: IslandPage; active: boolean }) {
  const inactivePage: IslandPage = targetPage === "todo" ? "agents" : "todo";
  return (
    <SlotView
      slot={runnerSlot}
      props={{ ...base, page: active ? targetPage : inactivePage }}
      select={(items) => items.filter((item) => !item.external && item.id === runnerId)}
    />
  );
});

const LivePageRunners = memo(function LivePageRunners(props: IslandRunnerProps) {
  return (
    <SlotView
      slot={runnerSlot}
      props={props}
      select={(items) => items.filter((item) => item.external === true || LIVE_PAGE_RUNNER_IDS.has(item.id))}
    />
  );
});

function logExternalShowError(error: unknown) {
  console.error("Failed to show the island for an external request", error);
}

function logExternalFocusError(error: unknown) {
  console.error("Failed to focus the island for an external request", error);
}

export const IslandRunners = memo(function IslandRunners({ page, ...base }: IslandRunnerProps) {
  const cancelExternalFocus = useRef<(() => void) | null>(null);
  useEffect(() => () => cancelExternalFocus.current?.(), []);
  const { features, openEnabledPage, openIslandPage, takeClickFocus } = base;
  const openExternalPage = useCallback((target: IslandPage) => {
    cancelExternalFocus.current?.();
    const zone = effectivePageDockZone(features.pageLayout, target, features.enabledSides ?? NO_DOCKS);
    if (zone === "left" || zone === "right") {
      openEnabledPage(target);
      return;
    }
    cancelExternalFocus.current = openIslandPageWithFocus(target, {
      showIfHidden,
      openPage: openIslandPage,
      takeFocus: takeClickFocus,
      onShowError: logExternalShowError,
      onError: logExternalFocusError,
    });
  }, [features, openEnabledPage, openIslandPage, takeClickFocus]);
  const { paused } = useNoticePause();
  const runnerBase: BaseRunnerProps = { ...base, quiet: base.quiet || paused, openExternalPage };
  useCustomPanelPages();
  useTrayMenuOpenPage(base.openEnabledPage);
  useTrayMenuCommands();
  usePluginSpotlightRequests();
  useIslandDropGateway();
  usePluginIslandRequests();
  usePluginIslandControl({ mode: base.mode, page, openEnabledPage: base.openEnabledPage, collapseIsland: base.collapseIsland });
  const showQuitToast = useIslandQuitNotice(base.mode);
  return (
    <>
      {showQuitToast && <QuitGuardToast visible />}
      <BackgroundRunners {...runnerBase} />
      {MATCHED_PAGE_RUNNER_ENTRIES.map(([runnerId, targetPage]) => (
        <MatchedPageRunner
          key={runnerId}
          runnerId={runnerId}
          targetPage={targetPage}
          active={page === targetPage}
          {...runnerBase}
        />
      ))}
      <LivePageRunners {...runnerBase} page={page} />
    </>
  );
});
