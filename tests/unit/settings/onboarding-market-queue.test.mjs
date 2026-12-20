import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import {
  PERSONA_BUNDLE_MAP,
  applyPluginProgress,
  bundlesForPersonas,
  cancelInstallQueue,
  createInitialInstallQueue,
  enqueueBundleInstall,
  formatNodeMirrorLabel,
  isHostConnectionError,
  isOfflineFallbackNeeded,
  markPluginFailed,
  markPluginInstalled,
  markPluginInstalling,
  nextQueuedPlugin,
  onNodeReadyTransition,
  pendingInstallCount,
  planBundleInstallItems,
  requeuePluginForNode,
  retryFailedPlugin,
  summarizeInstallQueue,
} from "../../../src/desktop/ui/windows/onboarding/marketInstallQueue.ts";

const loc = (zh, en) => ({ "zh-CN": zh, en });

const REAL_BUNDLE_DOC = JSON.parse(
  readFileSync(new URL("../../../docs/features/onboarding-bundles.json", import.meta.url), "utf8"),
);
const REAL_BUNDLES = REAL_BUNDLE_DOC.bundles.map((bundle) => ({
  id: bundle.id,
  displayName: bundle.displayName,
  description: bundle.description,
  members: bundle.plugins.map((name) => ({ name, displayName: loc(name, name) })),
}));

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
    id: "persona-office",
    displayName: loc("办公", "Office"),
    description: loc("办公工具", "Office daily note tools"),
    members: [
      { name: "@fuyu/world-clock", displayName: loc("世界时钟", "World clock") },
      { name: "@fuyu/system-monitor", displayName: loc("系统监控", "System monitor") },
    ],
  },
  {
    id: "persona-student",
    displayName: loc("学生", "Student"),
    description: loc("番茄钟与学习", "Pomodoro study sessions"),
    members: [
      { name: "@fuyu/ecdict", displayName: loc("词典", "Dictionary") },
      { name: "@fuyu/pomodoro", displayName: loc("番茄钟", "Pomodoro") },
    ],
  },
  {
    id: "persona-designer",
    displayName: loc("设计", "Designer"),
    description: loc("设计、素材与音乐", "Manage asset drives while the music plays"),
    members: [
      { name: "@fuyu/weather", displayName: loc("天气", "Weather") },
    ],
  },
];

test("bundlesForPersonas uses explicit persona-to-bundle mapping on real onboarding bundles without keyword false positives", () => {
  assert.deepEqual(PERSONA_BUNDLE_MAP.office, ["persona-office"]);
  assert.deepEqual(bundlesForPersonas(["code"], REAL_BUNDLES), ["persona-developer", "persona-ai"]);
  assert.deepEqual(bundlesForPersonas(["office"], REAL_BUNDLES), ["persona-office"]);
  assert.deepEqual(bundlesForPersonas(["study"], REAL_BUNDLES), ["persona-student"]);
  assert.deepEqual(bundlesForPersonas(["fun"], REAL_BUNDLES), ["persona-designer"]);
  assert.deepEqual(bundlesForPersonas(["code", "office", "study"], REAL_BUNDLES), [
    "persona-developer",
    "persona-student",
    "persona-office",
    "persona-ai",
  ]);
  assert.deepEqual(bundlesForPersonas([], REAL_BUNDLES), []);

  const keywordTrap = [
    ...REAL_BUNDLES,
    {
      id: "unrelated-pomodoro-music-daily",
      displayName: loc("干扰套装", "Pomodoro music daily office developer"),
      description: loc("包含所有关键词的干扰项", "pomodoro office work study fun music daily developer ai"),
      members: [{ name: "@fuyu/trap", displayName: loc("干扰", "Trap") }],
    },
  ];
  assert.deepEqual(bundlesForPersonas(["office"], keywordTrap), ["persona-office"]);
  assert.deepEqual(bundlesForPersonas(["fun"], keywordTrap), ["persona-designer"]);
});

test("planBundleInstallItems deduplicates shared members across bundles and preserves installed state", () => {
  const items = planBundleInstallItems(
    ["persona-developer", "persona-office"],
    SAMPLE_BUNDLES,
    new Set(["@fuyu/system-monitor"]),
  );
  assert.deepEqual(
    items.map((item) => [item.name, item.status]),
    [
      ["@fuyu/github-issues", "queued"],
      ["@fuyu/system-monitor", "installed"],
      ["@fuyu/world-clock", "queued"],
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
  assert.equal(pendingInstallCount(queue), 2);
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
  assert.deepEqual(transition.queue.bundleIds, ["persona-developer", "persona-designer"]);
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

test("requeuePluginForNode, cancelInstallQueue and isHostConnectionError handle connection losses and cancellations cleanly", () => {
  assert.equal(isHostConnectionError({ code: "peer-gone" }), true);
  assert.equal(isHostConnectionError({ code: "not-ready" }), true);
  assert.equal(isHostConnectionError({ code: "timeout" }), true);
  assert.equal(isHostConnectionError({ code: "bad-package" }), false);
  assert.equal(isHostConnectionError(new Error("checksum mismatch")), false);

  let queue = enqueueBundleInstall(createInitialInstallQueue(), {
    bundleIds: ["persona-developer"],
    personas: ["code"],
    bundles: SAMPLE_BUNDLES,
    installedIds: new Set(),
    nodeReady: true,
  });
  queue = markPluginInstalling(queue, "@fuyu/github-issues");
  queue = requeuePluginForNode(queue, "@fuyu/github-issues");
  assert.equal(queue.queuedForNode, true);
  assert.deepEqual(
    queue.items.map((item) => item.status),
    ["waiting-node", "waiting-node"],
  );

  const cleared = cancelInstallQueue(queue);
  assert.equal(cleared.items.length, 0);
  assert.equal(cleared.queuedForNode, false);
  assert.equal(pendingInstallCount(cleared), 0);
});

test("offline fallback triggers when Node fails, host is disabled, or catalog fails without bundles, and mirror label strips paths", () => {
  assert.equal(
    isOfflineFallbackNeeded({ node: { state: "failed", error: "offline", cause: "network" }, hostConnected: false, catalogError: null, bundleCount: 0 }),
    true,
  );
  assert.equal(
    isOfflineFallbackNeeded({ node: null, hostEnabled: false, hostInitialized: true, hostConnected: false, catalogError: null, bundleCount: 0 }),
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
