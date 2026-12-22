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
  createInitialInstallQueue,
  isOfflineFallbackNeeded,
  pendingInstallCount,
  summarizeInstallQueue,
  type InstallQueueSummary,
  type OnboardingInstallQueue,
} from "./marketInstallQueue";
import { createOnboardingInstallRunner, type OnboardingInstallRunner } from "./marketInstallRunner";
import type { Persona } from "./personas";

const NODE_POLL_MS = 1000;
const market = windowServices.get(marketV1);

export interface OnboardingRuntimeController {
  hostInitialized: boolean;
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
  pendingCount: number;
  retryNode: () => void;
  markNodeChecking: () => void;
  refreshCatalog: () => void;
  setManualAllowed: (allowed: boolean) => Promise<boolean>;
  queueBundles: (bundleIds: readonly string[], personas?: readonly Persona[], availableBundles?: readonly RecommendedBundle[]) => void;
  retryPlugin: (name: string) => void;
  cancelQueue: () => void;
}

function sameNodeStatus(a: HostNodeStatus | null, b: HostNodeStatus | null): boolean {
  if (a === b) return true;
  if (!a || !b || a.state !== b.state) return false;
  if (a.state === "downloading" && b.state === "downloading") {
    return a.downloaded === b.downloaded && a.total === b.total && (a.source ?? null) === (b.source ?? null);
  }
  if (a.state === "failed" && b.state === "failed") {
    return a.error === b.error && a.cause === b.cause && JSON.stringify(a.tried) === JSON.stringify(b.tried);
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
  const errorTextRef = useRef(errorText);
  errorTextRef.current = errorText;

  const [hostInitialized, setHostInitialized] = useState(false);
  const [hostEnabled, setHostEnabled] = useState(false);
  const [hostPortReady, setHostPortReady] = useState(false);
  const [windowServiceReady, setWindowServiceReady] = useState(() => windowServices.has(marketV1.name));
  const [node, setNode] = useState<HostNodeStatus | null>(null);
  const [pollRound, setPollRound] = useState(0);
  const [catalog, setCatalog] = useState<MarketCatalogSnapshot | null>(null);
  const [catalogLoading, setCatalogLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [queue, setQueue] = useState<OnboardingInstallQueue>(createInitialInstallQueue);

  const bundlesRef = useRef(fallbackBundles);
  const firstRefreshRef = useRef(false);
  const loadCatalogRef = useRef<() => void>(() => undefined);

  const runnerRef = useRef<OnboardingInstallRunner | null>(null);
  if (!runnerRef.current) {
    runnerRef.current = createOnboardingInstallRunner({
      installMarket: (name) => market.installMarket({ name }),
      subscribeProgress: (listener) => market.on("installProgress", listener),
      onInstalled: (name) => {
        void requestIslandPluginSpotlight(name).catch(() => undefined);
      },
      onBatchComplete: () => loadCatalogRef.current(),
      onChange: (next) => setQueue(next),
      formatError: (error) => errorTextRef.current(error),
    });
  }

  useEffect(() => () => {
    runnerRef.current?.cancel();
  }, []);

  const liveBundles = useMemo(() => {
    const fromCatalog = recommendedBundles(catalog);
    return fromCatalog.length > 0 ? fromCatalog : fallbackBundles;
  }, [catalog, fallbackBundles]);
  bundlesRef.current = liveBundles;

  const installedIds = useMemo(
    () => new Set((catalog?.installed ?? []).map((item) => item.id)),
    [catalog],
  );

  const nodeReadyState = node === null || node.state === "ready";
  const hostConnected = hostPortReady && windowServiceReady;
  const nodeReady = nodeReadyState && hostConnected;
  const manualAllowed = catalog?.manualAllowed === true;

  useEffect(() => {
    const syncService = () => setWindowServiceReady(windowServices.has(marketV1.name));
    syncService();
    const offWatch = windowServices.watch(syncService);
    const detach = attachWindowHostServices("onboarding");
    return () => {
      offWatch();
      detach();
    };
  }, []);

  const needsPoll = !hostInitialized || (hostEnabled && (!hostPortReady || !nodeReadyState) && node?.state !== "failed");

  useEffect(() => {
    let live = true;
    const read = () => {
      void getPluginHostConnection()
        .then((raw) => {
          if (!live) return;
          const info = normalizeConnection(raw);
          setHostInitialized(true);
          setHostEnabled(info.enabled);
          const nextNode = info.node ?? null;
          setNode((current) => (sameNodeStatus(current, nextNode) ? current : nextNode));
          setHostPortReady(info.enabled && info.port !== null && info.token !== null);
        })
        .catch(() => {
          if (live) setHostInitialized(true);
        });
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
    if (!hostConnected) return;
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

  loadCatalogRef.current = loadCatalog;

  useEffect(() => {
    if (!hostConnected) return;
    loadCatalog();
    const offChanged = market.on("changed", loadCatalog);
    return () => {
      void offChanged();
    };
  }, [hostConnected, loadCatalog]);

  useEffect(() => {
    runnerRef.current?.setCatalog(liveBundles, installedIds);
  }, [installedIds, liveBundles]);

  useEffect(() => {
    runnerRef.current?.setReadiness({
      nodeReady: nodeReadyState,
      hostPortReady,
      windowReady: windowServiceReady,
    });
  }, [hostPortReady, nodeReadyState, windowServiceReady]);

  const retryNode = useCallback(() => {
    setNode({ state: "checking" });
    void retryPluginHostNode()
      .catch(() => false)
      .then(() => setPollRound((value) => value + 1));
  }, []);

  const markNodeChecking = useCallback(() => {
    setNode({ state: "checking" });
    setHostPortReady(false);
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
      runnerRef.current?.enqueue({ bundleIds, personas, bundles: availableBundles });
    },
    [],
  );

  const retryPlugin = useCallback((name: string) => {
    runnerRef.current?.retry(name);
  }, []);

  const cancelQueue = useCallback(() => {
    runnerRef.current?.cancel();
  }, []);

  const summary = useMemo(() => summarizeInstallQueue(queue), [queue]);
  const pendingCount = useMemo(() => pendingInstallCount(queue), [queue]);
  const offlineNeeded = isOfflineFallbackNeeded({
    node,
    hostEnabled,
    hostInitialized,
    hostConnected,
    catalogError,
    bundleCount: liveBundles.length,
  });

  return {
    hostInitialized,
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
    pendingCount,
    retryNode,
    markNodeChecking,
    refreshCatalog,
    setManualAllowed,
    queueBundles,
    retryPlugin,
    cancelQueue,
  };
}
