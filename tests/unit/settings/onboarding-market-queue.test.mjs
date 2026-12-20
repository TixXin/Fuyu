import assert from "node:assert/strict";
import test from "node:test";
import {
  applyPluginProgress,
  bundlesForPersonas,
  createInitialInstallQueue,
  enqueueBundleInstall,
  formatNodeMirrorLabel,
  isOfflineFallbackNeeded,
  markPluginFailed,
  markPluginInstalled,
  markPluginInstalling,
  nextQueuedPlugin,
  onNodeReadyTransition,
  planBundleInstallItems,
  retryFailedPlugin,
  summarizeInstallQueue,
} from "../../../src/desktop/ui/windows/onboarding/marketInstallQueue.ts";

const loc = (zh, en) => ({ "zh-CN": zh, en });

const SAMPLE_BUNDLES = [
  {
    id: "persona-developer",
    displayName: loc("开发者", "Developer"),
    description: loc("写代码常用插件", "Developer plugins"),
    members: [
      { name: "@fuyu/github-issues", displayName: loc("GitHub Issues", "GitHub Issues") },
      { name: "@fuyu/system-monitor", displayName: loc("系统监控", "System monitor") },
    ],
  },
  {
    id: "pomodoro-flow",
    displayName: loc("番茄工作法", "Pomodoro flow"),
    description: loc("专注与办公", "Focus and work"),
    members: [
      { name: "@fuyu/pomodoro", displayName: loc("番茄钟", "Pomodoro") },
      { name: "@fuyu/system-monitor", displayName: loc("系统监控", "System monitor") },
    ],
  },
  {
    id: "persona-student",
    displayName: loc("学习效率", "Study"),
    description: loc("背词与专注", "Study tools"),
    members: [
      { name: "@fuyu/ecdict", displayName: loc("词典", "Dictionary") },
      { name: "@fuyu/pomodoro", displayName: loc("番茄钟", "Pomodoro") },
    ],
  },
  {
    id: "persona-fun",
    displayName: loc("轻松娱乐", "Leisure"),
    description: loc("日常与天气", "Daily and weather"),
    members: [
      { name: "@fuyu/weather", displayName: loc("天气", "Weather") },
    ],
  },
];

test("bundlesForPersonas maps the 4 onboarding personas to market bundles in index order without duplicates", () => {
  assert.deepEqual(bundlesForPersonas(["code"], SAMPLE_BUNDLES), ["persona-developer"]);
  assert.deepEqual(bundlesForPersonas(["office"], SAMPLE_BUNDLES), ["pomodoro-flow"]);
  assert.deepEqual(bundlesForPersonas(["study"], SAMPLE_BUNDLES), ["pomodoro-flow", "persona-student"]);
  assert.deepEqual(bundlesForPersonas(["fun"], SAMPLE_BUNDLES), ["persona-fun"]);
  assert.deepEqual(bundlesForPersonas(["code", "office", "study"], SAMPLE_BUNDLES), [
    "persona-developer",
    "pomodoro-flow",
    "persona-student",
  ]);
  assert.deepEqual(bundlesForPersonas([], SAMPLE_BUNDLES), []);
});

test("planBundleInstallItems deduplicates shared members across bundles and preserves installed state", () => {
  const items = planBundleInstallItems(
    ["persona-developer", "pomodoro-flow"],
    SAMPLE_BUNDLES,
    new Set(["@fuyu/system-monitor"]),
  );
  assert.deepEqual(
    items.map((item) => [item.name, item.status]),
    [
      ["@fuyu/github-issues", "queued"],
      ["@fuyu/system-monitor", "installed"],
      ["@fuyu/pomodoro", "queued"],
    ],
  );
});

test("picking bundles while Node is not ready enters waiting-node state and auto-starts once Node and catalog become ready", () => {
  let queue = createInitialInstallQueue();
  queue = enqueueBundleInstall(queue, {
    bundleIds: ["persona-developer"],
    personas: ["code"],
    bundles: SAMPLE_BUNDLES,
    installedIds: new Set(),
    nodeReady: false,
  });
  assert.equal(queue.queuedForNode, true);
  assert.equal(nextQueuedPlugin(queue), null);
  assert.deepEqual(
    queue.items.map((item) => [item.name, item.status]),
    [
      ["@fuyu/github-issues", "waiting-node"],
      ["@fuyu/system-monitor", "waiting-node"],
    ],
  );

  const transition = onNodeReadyTransition(queue, {
    bundles: SAMPLE_BUNDLES,
    installedIds: new Set(["@fuyu/system-monitor"]),
  });
  assert.equal(transition.shouldAutoStart, true);
  assert.equal(transition.queue.queuedForNode, false);
  assert.equal(nextQueuedPlugin(transition.queue), "@fuyu/github-issues");
  assert.deepEqual(
    transition.queue.items.map((item) => [item.name, item.status]),
    [
      ["@fuyu/github-issues", "queued"],
      ["@fuyu/system-monitor", "installed"],
    ],
  );

  const second = onNodeReadyTransition(transition.queue, {
    bundles: SAMPLE_BUNDLES,
    installedIds: new Set(["@fuyu/system-monitor"]),
  });
  assert.equal(second.shouldAutoStart, false);
});

test("persona choice queued before catalog arrives resolves its bundles when Node and catalog become ready", () => {
  let queue = createInitialInstallQueue();
  queue = enqueueBundleInstall(queue, {
    bundleIds: [],
    personas: ["code", "fun"],
    bundles: [],
    installedIds: new Set(),
    nodeReady: false,
  });
  assert.equal(queue.queuedForNode, true);
  assert.equal(queue.items.length, 0);

  const transition = onNodeReadyTransition(queue, {
    bundles: SAMPLE_BUNDLES,
    installedIds: new Set(),
  });
  assert.equal(transition.shouldAutoStart, true);
  assert.deepEqual(transition.queue.bundleIds, ["persona-developer", "persona-fun"]);
  assert.deepEqual(
    transition.queue.items.map((item) => item.name),
    ["@fuyu/github-issues", "@fuyu/system-monitor", "@fuyu/weather"],
  );
});

test("a single plugin failure does not block remaining plugins and can be retried individually", () => {
  let queue = enqueueBundleInstall(createInitialInstallQueue(), {
    bundleIds: ["persona-developer"],
    personas: ["code"],
    bundles: SAMPLE_BUNDLES,
    installedIds: new Set(),
    nodeReady: true,
  });

  const first = nextQueuedPlugin(queue);
  assert.equal(first, "@fuyu/github-issues");
  queue = markPluginInstalling(queue, first);
  queue = applyPluginProgress(queue, {
    name: first,
    plugin: first,
    version: "1.0.0",
    step: 1,
    steps: 1,
    phase: "download",
    received: 512,
    total: 1024,
  });
  assert.equal(queue.items[0].phase, "download");
  assert.equal(queue.items[0].received, 512);
  queue = markPluginFailed(queue, first, "network timeout");

  const second = nextQueuedPlugin(queue);
  assert.equal(second, "@fuyu/system-monitor");
  queue = markPluginInstalling(queue, second);
  queue = markPluginInstalled(queue, second);
  assert.equal(nextQueuedPlugin(queue), null);

  const summary = summarizeInstallQueue(queue);
  assert.equal(summary.installed, 1);
  assert.equal(summary.failed, 1);
  assert.equal(summary.allDone, false);

  queue = retryFailedPlugin(queue, "@fuyu/github-issues", true);
  assert.equal(nextQueuedPlugin(queue), "@fuyu/github-issues");
  assert.equal(queue.items[0].error, null);
  assert.equal(queue.items[1].status, "installed");

  queue = markPluginInstalling(queue, "@fuyu/github-issues");
  queue = markPluginInstalled(queue, "@fuyu/github-issues");
  assert.equal(summarizeInstallQueue(queue).allDone, true);
});

test("offline fallback triggers when Node fails or catalog fails without bundles, and mirror label strips paths", () => {
  assert.equal(
    isOfflineFallbackNeeded({ node: { state: "failed", error: "offline", cause: "network" }, hostConnected: false, catalogError: null, bundleCount: 0 }),
    true,
  );
  assert.equal(
    isOfflineFallbackNeeded({ node: { state: "ready" }, hostConnected: true, catalogError: "offline", bundleCount: 0 }),
    true,
  );
  assert.equal(
    isOfflineFallbackNeeded({ node: { state: "downloading", downloaded: 10, total: 100 }, hostConnected: false, catalogError: null, bundleCount: 0 }),
    false,
  );
  assert.equal(formatNodeMirrorLabel("cdn.npmmirror.com"), "cdn.npmmirror.com");
  assert.equal(formatNodeMirrorLabel("https://mirrors.cloud.tencent.com/nodejs-release/v26.13.1/node.zip?x=1"), "mirrors.cloud.tencent.com");
  assert.equal(formatNodeMirrorLabel(""), null);
  assert.equal(formatNodeMirrorLabel(null), null);
});
