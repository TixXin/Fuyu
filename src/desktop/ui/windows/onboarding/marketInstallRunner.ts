import type { MarketInstallProgress } from "@fuyu/plugin-services";
import type { RecommendedBundle } from "../../lib/onboarding-bundle/recommend.ts";
import {
  applyPluginProgress,
  cancelInstallQueue,
  createInitialInstallQueue,
  enqueueBundleInstall,
  isHostConnectionError,
  markPluginFailed,
  markPluginInstalled,
  markPluginInstalling,
  nextQueuedPlugin,
  onNodeReadyTransition,
  requeuePluginForNode,
  retryFailedPlugin,
  type OnboardingInstallQueue,
} from "./marketInstallQueue.ts";
import type { Persona } from "./personas.ts";

export interface InstallRunnerReadiness {
  nodeReady: boolean;
  hostPortReady: boolean;
  windowReady: boolean;
}

export interface OnboardingInstallRunnerDeps {
  installMarket: (name: string) => Promise<unknown>;
  subscribeProgress?: (listener: (progress: MarketInstallProgress) => void) => () => void | Promise<void>;
  onInstalled?: (name: string) => void;
  onBatchComplete?: () => void;
  onChange?: (queue: OnboardingInstallQueue) => void;
  formatError?: (error: unknown) => string;
}

export interface OnboardingInstallRunner {
  getQueue: () => OnboardingInstallQueue;
  isReady: () => boolean;
  setCatalog: (bundles: readonly RecommendedBundle[], installedIds: ReadonlySet<string>) => void;
  setReadiness: (next: InstallRunnerReadiness) => void;
  enqueue: (options: {
    bundleIds: readonly string[];
    personas?: readonly Persona[];
    bundles?: readonly RecommendedBundle[];
  }) => void;
  retry: (name: string) => void;
  cancel: () => void;
}

export function createOnboardingInstallRunner(deps: OnboardingInstallRunnerDeps): OnboardingInstallRunner {
  let queue: OnboardingInstallQueue = createInitialInstallQueue();
  let bundles: readonly RecommendedBundle[] = [];
  let installedIds: ReadonlySet<string> = new Set();
  let readiness: InstallRunnerReadiness = { nodeReady: false, hostPortReady: false, windowReady: false };
  let running = false;
  let cancelToken = 0;

  const isReady = () => readiness.nodeReady && readiness.hostPortReady && readiness.windowReady;

  const commit = (updater: (current: OnboardingInstallQueue) => OnboardingInstallQueue): OnboardingInstallQueue => {
    const updated = updater(queue);
    if (updated === queue) return updated;
    queue = updated;
    deps.onChange?.(queue);
    return updated;
  };

  const pump = () => {
    if (running || !isReady()) return;
    if (!nextQueuedPlugin(queue)) return;
    running = true;
    const token = cancelToken;
    const offProgress = deps.subscribeProgress?.((progress) => {
      if (cancelToken !== token) return;
      commit((current) => applyPluginProgress(current, progress));
    });
    const run = async () => {
      let requeued = false;
      try {
        while (cancelToken === token) {
          if (!isReady()) {
            requeued = true;
            commit((current) => requeuePluginForNode(current, ""));
            break;
          }
          const pluginName = nextQueuedPlugin(queue);
          if (!pluginName) break;
          commit((current) => markPluginInstalling(current, pluginName));
          try {
            await deps.installMarket(pluginName);
            if (cancelToken !== token) break;
            commit((current) => markPluginInstalled(current, pluginName));
            deps.onInstalled?.(pluginName);
          } catch (error: unknown) {
            if (cancelToken !== token) break;
            if (isHostConnectionError(error)) {
              requeued = true;
              commit((current) => requeuePluginForNode(current, pluginName));
              break;
            }
            const message = deps.formatError ? deps.formatError(error) : (error instanceof Error ? error.message : String(error));
            commit((current) => markPluginFailed(current, pluginName, message));
          }
        }
        if (cancelToken === token && !requeued) deps.onBatchComplete?.();
      } finally {
        if (cancelToken === token) running = false;
        void offProgress?.();
      }
    };
    void run();
  };

  const tryAutoResume = () => {
    if (!isReady() || !queue.queuedForNode) return;
    if (bundles.length === 0 && queue.items.length === 0) return;
    const transition = onNodeReadyTransition(queue, { bundles, installedIds });
    if (transition.queue !== queue) {
      queue = transition.queue;
      deps.onChange?.(queue);
    }
    if (transition.shouldAutoStart) pump();
  };

  return {
    getQueue: () => queue,
    isReady,
    setCatalog(nextBundles, nextInstalled) {
      bundles = nextBundles;
      installedIds = nextInstalled;
      tryAutoResume();
    },
    setReadiness(next) {
      const wasReady = isReady();
      readiness = next;
      if (isReady() && (!wasReady || queue.queuedForNode)) {
        tryAutoResume();
        if (nextQueuedPlugin(queue)) pump();
      }
    },
    enqueue({ bundleIds, personas = [], bundles: available }) {
      const sourceBundles = available ?? bundles;
      if (available) bundles = available;
      const ready = isReady();
      const next = commit((current) =>
        enqueueBundleInstall(current, {
          bundleIds,
          personas,
          bundles: sourceBundles,
          installedIds,
          nodeReady: ready,
        }),
      );
      if (ready && nextQueuedPlugin(next)) pump();
    },
    retry(name) {
      const ready = isReady();
      const next = commit((current) => retryFailedPlugin(current, name, ready));
      if (ready && nextQueuedPlugin(next)) pump();
    },
    cancel() {
      cancelToken += 1;
      running = false;
      commit(() => cancelInstallQueue(queue));
    },
  };
}
