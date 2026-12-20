import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { marketV1, type MarketCatalogSnapshot } from "@fuyu/plugin-services";
import {
  getPluginHostConnection,
  requestIslandPluginSpotlight,
  retryPluginHostNode,
  type HostConnection,
  type HostNodeStatus,
} from "../../features/plugin-kernel/api";
import { attachWindowHostServices } from "../../features/plugin-kernel/hostServicesProxy";
import { windowServices } from "../../features/plugin-kernel/services";
import { useErrorText } from "../../i18n";
import { recommendedBundles, type RecommendedBundle } from "../../lib/onboarding-bundle/recommend";
import { saveOnboardingBundles } from "../../lib/onboarding-bundle/storage";
import { visibilityInterval } from "../../lib/useVisibilityInterval";
import {
  applyPluginProgress,
  createInitialInstallQueue,
  enqueueBundleInstall,
  isOfflineFallbackNeeded,
  markPluginFailed,
  markPluginInstalled,
  markPluginInstalling,
  nextQueuedPlugin,
  onNodeReadyTransition,
  retryFailedPlugin,
  summarizeInstallQueue,
  type InstallQueueSummary,
  type OnboardingInstallQueue,
} from "./marketInstallQueue";
import type { Persona } from "./personas";

const NODE_POLL_MS = 1000;
const market = windowServices.get(marketV1);

export interface OnboardingRuntimeController {
  hostEnabled: boolean;
  hostConnected: boolean;
  node: HostNodeStatus | null;
  nodeReady: boolean;
  bundles: readonly RecommendedBundle[];
  catalog: MarketCatalogSnapshot | null;
  catalogLoading: boolean;
  catalogError: string | null;
  manualAllowed: boolean;
  offlineNeeded: boolean;
  queue: OnboardingInstallQueue;
  summary: InstallQueueSummary;
  retryNode: () => void;
  markNodeChecking: () => void;
  refreshCatalog: () => void;
  setManualAllowed: (allowed: boolean) => Promise<boolean>;
  queueBundles: (bundleIds: readonly string[], personas?: readonly Persona[], availableBundles?: readonly RecommendedBundle[]) => void;
  retryPlugin: (name: string) => void;
}

function sameNodeStatus(a: HostNodeStatus | null, b: HostNodeStatus | null): boolean {
  if (a === b) return true;
  if (!a || !b || a.state !== b.state) return false;
  if (a.state === "downloading" && b.state === "downloading") {
    return a.downloaded === b.downloaded && a.total === b.total && (a.source ?? null) === (b.source ?? null);
  }
  if (a.state === "failed" && b.state === "failed") {
    return a.error === b.error && a.cause === b.cause;
  }
  return true;
}

function normalizeConnection(raw: HostConnection | null | undefined): HostConnection {
  if (!raw || typeof raw !== "object") {
    return { enabled: false, port: null, token: null, generation: null, node: null };
  }
  return raw;
}

export function useOnboardingRuntime(fallbackBundles: readonly RecommendedBundle[]): OnboardingRuntimeController {
  const errorText = useErrorText();
  const [hostEnabled, setHostEnabled] = useState(false);
  const [hostConnected, setHostConnected] = useState(false);
  const [node, setNode] = useState<HostNodeStatus | null>(null);
  const [pollRound, setPollRound] = useState(0);
  const [catalog, setCatalog] = useState<MarketCatalogSnapshot | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [queue, setQueue] = useState<OnboardingInstallQueue>(createInitialInstallQueue);

  const queueRef = useRef(queue);
  queueRef.current = queue;
  const bundlesRef = useRef(fallbackBundles);
  const runningRef = useRef(false);
  const firstRefreshRef = useRef(false);

  const liveBundles = useMemo(() => {
    const fromCatalog = recommendedBundles(catalog);
    return fromCatalog.length > 0 ? fromCatalog : fallbackBundles;
  }, [catalog, fallbackBundles]);
  bundlesRef.current = liveBundles;

  const installedIds = useMemo(
    () => new Set((catalog?.installed ?? []).map((item) => item.id)),
    [catalog],
  );
  const nodeReady = (node === null || node.state === "ready") && hostConnected;
  const manualAllowed = catalog?.manualAllowed === true;

  useEffect(() => attachWindowHostServices("onboarding"), []);

  const nodeReadyState = node === null || node.state === "ready";
  const needsPoll = !hostEnabled || !hostConnected || !nodeReadyState;

  useEffect(() => {
    let live = true;
    const read = () => {
      void getPluginHostConnection()
        .then((raw) => {
          if (!live) return;
          const info = normalizeConnection(raw);
          setHostEnabled(info.enabled);
          const nextNode = info.node ?? null;
          setNode((current) => (sameNodeStatus(current, nextNode) ? current : nextNode));
          setHostConnected(info.enabled && info.port !== null && info.token !== null);
        })
        .catch(() => undefined);
    };
    read();
    if (!needsPoll) return () => { live = false; };
    const stop = visibilityInterval(read, NODE_POLL_MS);
    return () => {
      live = false;
      stop();
    };
  }, [needsPoll, pollRound]);

  const applySnapshot = useCallback((next: MarketCatalogSnapshot) => {
    setCatalog(next);
    setCatalogError(next.error ?? null);
    const offered = recommendedBundles(next);
    if (offered.length > 0) saveOnboardingBundles(offered);
  }, []);

  const refreshCatalog = useCallback(() => {
    setCatalogLoading(true);
    setCatalogError(null);
    void market
      .refresh()
      .then((next) => applySnapshot(next))
      .catch((error: unknown) => setCatalogError(errorText(error)))
      .finally(() => setCatalogLoading(false));
  }, [applySnapshot, errorText]);

  const loadCatalog = useCallback(() => {
    void market
      .catalog()
      .then((next) => {
        applySnapshot(next);
        if (!firstRefreshRef.current && next.plugins.length === 0 && !next.error) {
          firstRefreshRef.current = true;
          refreshCatalog();
        }
      })
      .catch((error: unknown) => {
        if (hostConnected) setCatalogError(errorText(error));
      });
  }, [applySnapshot, errorText, hostConnected, refreshCatalog]);

  useEffect(() => {
    if (!hostConnected) return;
    loadCatalog();
    const offWatch = windowServices.watch(loadCatalog);
    const offChanged = market.on("changed", loadCatalog);
    return () => {
      offWatch();
      void offChanged();
    };
  }, [hostConnected, loadCatalog]);

  const commitQueue = useCallback(
    (updater: (current: OnboardingInstallQueue) => OnboardingInstallQueue): OnboardingInstallQueue => {
      const updated = updater(queueRef.current);
      if (updated === queueRef.current) return updated;
      queueRef.current = updated;
      setQueue(updated);
      return updated;
    },
    [],
  );

  const pumpQueue = useCallback(() => {
    if (runningRef.current) return;
    const next = nextQueuedPlugin(queueRef.current);
    if (!next) return;
    runningRef.current = true;
    const run = async () => {
      const offProgress = market.on("installProgress", (progress) => {
        commitQueue((current) => applyPluginProgress(current, progress));
      });
      try {
        while (true) {
          const pluginName = nextQueuedPlugin(queueRef.current);
          if (!pluginName) break;
          commitQueue((current) => markPluginInstalling(current, pluginName));
          try {
            await market.installMarket({ name: pluginName });
            commitQueue((current) => markPluginInstalled(current, pluginName));
            void requestIslandPluginSpotlight(pluginName).catch(() => undefined);
          } catch (error: unknown) {
            const message = errorText(error);
            commitQueue((current) => markPluginFailed(current, pluginName, message));
          }
        }
        loadCatalog();
      } finally {
        runningRef.current = false;
        void offProgress();
      }
    };
    void run();
  }, [commitQueue, errorText, loadCatalog]);

  useEffect(() => {
    if (!nodeReady || !queue.queuedForNode) return;
    const readyForBundles = liveBundles.length > 0 || queue.items.length > 0;
    if (!readyForBundles) return;
    const transition = onNodeReadyTransition(queueRef.current, {
      bundles: liveBundles,
      installedIds,
    });
    if (transition.queue !== queueRef.current) {
      queueRef.current = transition.queue;
      setQueue(transition.queue);
    }
    if (transition.shouldAutoStart) pumpQueue();
  }, [installedIds, liveBundles, nodeReady, pumpQueue, queue.items.length, queue.queuedForNode]);

  const retryNode = useCallback(() => {
    setNode({ state: "checking" });
    void retryPluginHostNode()
      .catch(() => false)
      .then(() => setPollRound((value) => value + 1));
  }, []);

  const markNodeChecking = useCallback(() => {
    setNode({ state: "checking" });
    setHostConnected(false);
    setPollRound((value) => value + 1);
  }, []);

  const setManualAllowed = useCallback(async (allowed: boolean): Promise<boolean> => {
    const result = await market.setManualAllowed({ allowed });
    setCatalog((current) => (current ? { ...current, manualAllowed: result.manualAllowed } : current));
    loadCatalog();
    return result.manualAllowed;
  }, [loadCatalog]);

  const queueBundles = useCallback(
    (bundleIds: readonly string[], personas: readonly Persona[] = [], availableBundles: readonly RecommendedBundle[] = bundlesRef.current) => {
      const next = commitQueue((current) =>
        enqueueBundleInstall(current, {
          bundleIds,
          personas,
          bundles: availableBundles,
          installedIds,
          nodeReady,
        }),
      );
      if (nodeReady && nextQueuedPlugin(next)) pumpQueue();
    },
    [commitQueue, installedIds, nodeReady, pumpQueue],
  );

  const retryPlugin = useCallback(
    (name: string) => {
      const next = commitQueue((current) => retryFailedPlugin(current, name, nodeReady));
      if (nodeReady && nextQueuedPlugin(next)) pumpQueue();
    },
    [commitQueue, nodeReady, pumpQueue],
  );

  const summary = useMemo(() => summarizeInstallQueue(queue), [queue]);
  const offlineNeeded = isOfflineFallbackNeeded({
    node,
    hostConnected,
    catalogError,
    bundleCount: liveBundles.length,
  });

  return {
    hostEnabled,
    hostConnected,
    node,
    nodeReady,
    bundles: liveBundles,
    catalog,
    catalogLoading,
    catalogError,
    manualAllowed,
    offlineNeeded,
    queue,
    summary,
    retryNode,
    markNodeChecking,
    refreshCatalog,
    setManualAllowed,
    queueBundles,
    retryPlugin,
  };
}
