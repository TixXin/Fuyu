import type { MarketInstallPhase, MarketInstallProgress } from "@fuyu/plugin-services";
import type { HostNodeStatus } from "../../features/plugin-kernel/types.ts";
import type { BundleText, RecommendedBundle } from "../../lib/onboarding-bundle/recommend.ts";
import type { Persona } from "./personas.ts";

export type OnboardingInstallItemStatus = "waiting-node" | "queued" | "installing" | "installed" | "failed";

export interface OnboardingInstallItem {
  name: string;
  displayName: BundleText;
  status: OnboardingInstallItemStatus;
  phase: MarketInstallPhase | null;
  received: number;
  total: number | null;
  error: string | null;
}

export interface OnboardingInstallQueue {
  bundleIds: readonly string[];
  personas: readonly Persona[];
  queuedForNode: boolean;
  items: readonly OnboardingInstallItem[];
}

export interface InstallQueueSummary {
  total: number;
  installed: number;
  installing: number;
  queued: number;
  waitingNode: number;
  failed: number;
  active: boolean;
  allDone: boolean;
}

export const PERSONA_BUNDLE_MAP: Readonly<Record<Persona, readonly string[]>> = {
  code: ["persona-developer", "persona-ai"],
  office: ["persona-office"],
  study: ["persona-student"],
  fun: ["persona-designer"],
};

const CONNECTION_ERROR_CODES = new Set(["peer-gone", "not-ready", "timeout"]);

export function bundlesForPersonas(personas: readonly Persona[], bundles: readonly RecommendedBundle[]): string[] {
  if (personas.length === 0 || bundles.length === 0) return [];
  const wanted = new Set<string>();
  for (const persona of personas) {
    for (const bundleId of PERSONA_BUNDLE_MAP[persona] ?? []) {
      wanted.add(bundleId);
    }
  }
  return bundles.filter((bundle) => wanted.has(bundle.id)).map((bundle) => bundle.id);
}

export function planBundleInstallItems(
  bundleIds: readonly string[],
  bundles: readonly RecommendedBundle[],
  installedIds: ReadonlySet<string> = new Set(),
  waitingNode = false,
): OnboardingInstallItem[] {
  const byId = new Map(bundles.map((bundle) => [bundle.id, bundle]));
  const seen = new Set<string>();
  const items: OnboardingInstallItem[] = [];
  for (const id of bundleIds) {
    const bundle = byId.get(id);
    if (!bundle) continue;
    for (const member of bundle.members) {
      if (seen.has(member.name)) continue;
      seen.add(member.name);
      const installed = installedIds.has(member.name);
      items.push({
        name: member.name,
        displayName: member.displayName,
        status: installed ? "installed" : waitingNode ? "waiting-node" : "queued",
        phase: null,
        received: 0,
        total: null,
        error: null,
      });
    }
  }
  return items;
}

export function createInitialInstallQueue(): OnboardingInstallQueue {
  return { bundleIds: [], personas: [], queuedForNode: false, items: [] };
}

export function cancelInstallQueue(_queue?: OnboardingInstallQueue): OnboardingInstallQueue {
  return createInitialInstallQueue();
}

export function enqueueBundleInstall(
  current: OnboardingInstallQueue,
  options: {
    bundleIds: readonly string[];
    personas?: readonly Persona[];
    bundles: readonly RecommendedBundle[];
    installedIds?: ReadonlySet<string>;
    nodeReady: boolean;
  },
): OnboardingInstallQueue {
  const installedIds = new Set(options.installedIds ?? []);
  for (const item of current.items) {
    if (item.status === "installed") installedIds.add(item.name);
  }
  const personas = [...(options.personas ?? current.personas)];
  const explicitIds = [...new Set(options.bundleIds)];
  const resolvedIds = explicitIds.length > 0 ? explicitIds : bundlesForPersonas(personas, options.bundles);
  const items = planBundleInstallItems(resolvedIds, options.bundles, installedIds, !options.nodeReady);
  const hasPending = items.some((item) => item.status !== "installed");
  const waiting = !options.nodeReady && (hasPending || resolvedIds.length > 0 || personas.length > 0);
  return {
    bundleIds: resolvedIds,
    personas,
    queuedForNode: waiting,
    items,
  };
}

export function onNodeReadyTransition(
  current: OnboardingInstallQueue,
  options: {
    bundles: readonly RecommendedBundle[];
    installedIds?: ReadonlySet<string>;
  },
): { queue: OnboardingInstallQueue; shouldAutoStart: boolean } {
  if (!current.queuedForNode) return { queue: current, shouldAutoStart: false };
  const installedIds = new Set(options.installedIds ?? []);
  for (const item of current.items) {
    if (item.status === "installed") installedIds.add(item.name);
  }
  const bundleIds = current.bundleIds.length > 0
    ? [...current.bundleIds]
    : bundlesForPersonas(current.personas, options.bundles);
  let items: OnboardingInstallItem[];
  if (current.items.length > 0) {
    items = current.items.map((item) => {
      if (installedIds.has(item.name) || item.status === "installed") {
        return { ...item, status: "installed", phase: null, error: null };
      }
      if (item.status === "waiting-node") {
        return { ...item, status: "queued", phase: null, error: null };
      }
      return item;
    });
  } else {
    items = planBundleInstallItems(bundleIds, options.bundles, installedIds, false);
  }
  const queue: OnboardingInstallQueue = {
    bundleIds,
    personas: current.personas,
    queuedForNode: false,
    items,
  };
  return { queue, shouldAutoStart: nextQueuedPlugin(queue) !== null };
}

export function nextQueuedPlugin(queue: OnboardingInstallQueue): string | null {
  return queue.items.find((item) => item.status === "queued")?.name ?? null;
}

export function markPluginInstalling(queue: OnboardingInstallQueue, name: string): OnboardingInstallQueue {
  return {
    ...queue,
    items: queue.items.map((item) =>
      item.name === name
        ? { ...item, status: "installing", phase: item.phase ?? "download", error: null }
        : item,
    ),
  };
}

export function applyPluginProgress(queue: OnboardingInstallQueue, progress: MarketInstallProgress): OnboardingInstallQueue {
  let changed = false;
  const items = queue.items.map((item) => {
    if (item.name !== progress.name && item.name !== progress.plugin) return item;
    if (item.status !== "installing" && item.status !== "queued") return item;
    changed = true;
    return {
      ...item,
      status: "installing" as const,
      phase: progress.phase,
      received: progress.received,
      total: progress.total,
    };
  });
  return changed ? { ...queue, items } : queue;
}

export function markPluginInstalled(queue: OnboardingInstallQueue, name: string): OnboardingInstallQueue {
  return {
    ...queue,
    items: queue.items.map((item) =>
      item.name === name
        ? { ...item, status: "installed", phase: null, received: item.total ?? item.received, error: null }
        : item,
    ),
  };
}

export function markPluginFailed(queue: OnboardingInstallQueue, name: string, error: string): OnboardingInstallQueue {
  return {
    ...queue,
    items: queue.items.map((item) =>
      item.name === name
        ? { ...item, status: "failed", phase: null, error }
        : item,
    ),
  };
}

export function isHostConnectionError(error: unknown): boolean {
  if (!error || typeof error !== "object") return false;
  const code = (error as { code?: unknown }).code;
  return typeof code === "string" && CONNECTION_ERROR_CODES.has(code);
}

export function requeuePluginForNode(queue: OnboardingInstallQueue, name: string): OnboardingInstallQueue {
  return {
    ...queue,
    queuedForNode: true,
    items: queue.items.map((item) => {
      if (item.name === name || item.status === "queued" || item.status === "installing") {
        return {
          ...item,
          status: "waiting-node" as const,
          phase: null,
          received: 0,
          total: null,
          error: null,
        };
      }
      return item;
    }),
  };
}

export function retryFailedPlugin(queue: OnboardingInstallQueue, name: string, nodeReady: boolean): OnboardingInstallQueue {
  let retried = false;
  const items = queue.items.map((item) => {
    if (item.name !== name || item.status !== "failed") return item;
    retried = true;
    return {
      ...item,
      status: nodeReady ? ("queued" as const) : ("waiting-node" as const),
      phase: null,
      received: 0,
      total: null,
      error: null,
    };
  });
  if (!retried) return queue;
  return {
    ...queue,
    queuedForNode: queue.queuedForNode || !nodeReady,
    items,
  };
}

export function summarizeInstallQueue(queue: OnboardingInstallQueue): InstallQueueSummary {
  let installed = 0;
  let installing = 0;
  let queued = 0;
  let waitingNode = 0;
  let failed = 0;
  for (const item of queue.items) {
    if (item.status === "installed") installed += 1;
    else if (item.status === "installing") installing += 1;
    else if (item.status === "queued") queued += 1;
    else if (item.status === "waiting-node") waitingNode += 1;
    else if (item.status === "failed") failed += 1;
  }
  const total = queue.items.length;
  const active = installing > 0 || queued > 0 || waitingNode > 0 || queue.queuedForNode;
  const allDone = total > 0 && installed === total && failed === 0 && !queue.queuedForNode;
  return { total, installed, installing, queued, waitingNode, failed, active, allDone };
}

export function pendingInstallCount(queue: OnboardingInstallQueue): number {
  const summary = summarizeInstallQueue(queue);
  return summary.installing + summary.queued + summary.waitingNode;
}

export function isOfflineFallbackNeeded(options: {
  node: HostNodeStatus | null;
  hostEnabled?: boolean;
  hostInitialized?: boolean;
  hostConnected: boolean;
  catalogError: string | null;
  bundleCount: number;
}): boolean {
  if (options.node?.state === "failed") return true;
  if (options.hostInitialized && options.hostEnabled === false) return true;
  if (options.catalogError !== null && options.bundleCount === 0) return true;
  if (options.node?.state === "ready" && !options.hostConnected && options.catalogError !== null) return true;
  return false;
}

export function formatNodeMirrorLabel(source: string | null | undefined): string | null {
  if (typeof source !== "string") return null;
  const trimmed = source.trim();
  if (!trimmed) return null;
  if (trimmed.includes("://")) {
    try {
      const host = new URL(trimmed).hostname;
      return host || null;
    } catch {
      return null;
    }
  }
  const slash = trimmed.indexOf("/");
  const host = (slash >= 0 ? trimmed.slice(0, slash) : trimmed).trim();
  return host || null;
}
