import assert from "node:assert/strict";
import test from "node:test";
import { createWindowServices } from "@fuyu/plugin-base/client/window-services";
import { marketV1 } from "@fuyu/plugin-services";
import { attachWindowHostServices } from "../../../src/desktop/ui/features/plugin-kernel/hostServicesProxy.ts";
import {
  cancelInstallQueue,
  pendingInstallCount,
  summarizeInstallQueue,
} from "../../../src/desktop/ui/windows/onboarding/marketInstallQueue.ts";
import { createOnboardingInstallRunner } from "../../../src/desktop/ui/windows/onboarding/marketInstallRunner.ts";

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
];

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

async function flushMicrotasks() {
  for (let i = 0; i < 6; i += 1) await Promise.resolve();
}

test("auto-resume waits for window-to-host readiness after host port is up, and requeues on transient connection errors", async () => {
  const calls = [];
  let failOnceWithPeerGone = false;
  const runner = createOnboardingInstallRunner({
    installMarket: async (name) => {
      calls.push(name);
      if (failOnceWithPeerGone) {
        failOnceWithPeerGone = false;
        const error = new Error("the plugin host is not connected");
        error.code = "peer-gone";
        throw error;
      }
    },
  });

  runner.setCatalog(SAMPLE_BUNDLES, new Set());
  runner.setReadiness({ nodeReady: false, hostPortReady: false, windowReady: false });
  runner.enqueue({ bundleIds: ["persona-developer"], personas: ["code"] });
  assert.equal(runner.getQueue().queuedForNode, true);
  assert.equal(pendingInstallCount(runner.getQueue()), 2);

  runner.setReadiness({ nodeReady: true, hostPortReady: true, windowReady: false });
  await flushMicrotasks();
  assert.deepEqual(calls, [], "must wait while host port is up but window connection is not ready yet");
  assert.equal(runner.getQueue().queuedForNode, true);
  assert.equal(summarizeInstallQueue(runner.getQueue()).failed, 0);

  failOnceWithPeerGone = true;
  runner.setReadiness({ nodeReady: true, hostPortReady: true, windowReady: true });
  await flushMicrotasks();
  assert.deepEqual(calls, ["@fuyu/github-issues"]);
  assert.equal(runner.getQueue().queuedForNode, true, "peer-gone returns the queue to waiting-node instead of failing the batch");
  assert.equal(summarizeInstallQueue(runner.getQueue()).failed, 0);
  assert.deepEqual(
    runner.getQueue().items.map((item) => item.status),
    ["waiting-node", "waiting-node"],
  );

  runner.setReadiness({ nodeReady: true, hostPortReady: true, windowReady: false });
  runner.setReadiness({ nodeReady: true, hostPortReady: true, windowReady: true });
  await flushMicrotasks();
  assert.deepEqual(calls, ["@fuyu/github-issues", "@fuyu/github-issues", "@fuyu/system-monitor"]);
  assert.equal(summarizeInstallQueue(runner.getQueue()).allDone, true);
});

test("cancelling an active install queue clears state immediately and ignores late in-flight resolutions", async () => {
  const firstInstall = deferred();
  const calls = [];
  const runner = createOnboardingInstallRunner({
    installMarket: (name) => {
      calls.push(name);
      if (name === "@fuyu/github-issues") return firstInstall.promise;
      return Promise.resolve();
    },
  });

  runner.setCatalog(SAMPLE_BUNDLES, new Set());
  runner.setReadiness({ nodeReady: true, hostPortReady: true, windowReady: true });
  runner.enqueue({ bundleIds: ["persona-developer"], personas: ["code"] });
  await flushMicrotasks();

  assert.deepEqual(calls, ["@fuyu/github-issues"]);
  assert.equal(pendingInstallCount(runner.getQueue()), 2);
  assert.equal(summarizeInstallQueue(runner.getQueue()).active, true);

  runner.cancel();
  assert.deepEqual(runner.getQueue(), cancelInstallQueue(runner.getQueue()));
  assert.equal(runner.getQueue().items.length, 0);
  assert.equal(runner.getQueue().queuedForNode, false);
  assert.equal(summarizeInstallQueue(runner.getQueue()).active, false);

  firstInstall.resolve();
  await flushMicrotasks();
  assert.deepEqual(calls, ["@fuyu/github-issues"], "cancelled queue must not start subsequent plugins");
  assert.equal(runner.getQueue().items.length, 0, "late resolution must not leave half-installed state in queue");
});

test("attachWindowHostServices clears remote market/v1 availability on disconnect and restores it on welcome snapshot", async () => {
  const services = createWindowServices();
  let connectorOptions = null;
  const watchEvents = [];
  const offWatch = services.watch(() => watchEvents.push(services.has(marketV1.name)));

  const detach = attachWindowHostServices("onboarding", {
    getConnection: async () => ({ enabled: true, port: 43123, token: "tok" }),
    services,
    connect: (options) => {
      connectorOptions = options;
      return {
        call: () => Promise.reject(new Error("not used")),
        close: () => undefined,
      };
    },
  });
  await flushMicrotasks();
  assert.ok(connectorOptions);
  assert.equal(services.has(marketV1.name), false, "market/v1 is unavailable until the welcome snapshot arrives");

  connectorOptions.onSnapshot({ services: [{ name: marketV1.name, plugin: "updater", methods: [], events: [] }] }, { seq: 1, fresh: true });
  assert.equal(services.has(marketV1.name), true, "welcome snapshot marks window connection ready");

  connectorOptions.onState?.("reconnecting", "socket closed");
  assert.equal(services.has(marketV1.name), false, "disconnect clears stale remote service readiness");

  connectorOptions.onSnapshot({ services: [{ name: marketV1.name, plugin: "updater", methods: [], events: [] }] }, { seq: 2, fresh: true });
  assert.equal(services.has(marketV1.name), true);
  assert.ok(watchEvents.includes(true) && watchEvents.includes(false));

  offWatch();
  detach();
});
