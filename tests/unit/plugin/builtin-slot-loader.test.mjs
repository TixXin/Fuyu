import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import {
  createBuiltinModuleLoader,
  createLazyRetryController,
  createWatchedBuiltinLoaderWith,
  indexBuiltinModules,
  ownerMapFromCatalog,
  rootOfPluginPath,
  shouldLoadBuiltinFeature,
  shouldLoadBuiltinModule,
  waitWithTimeout,
} from "../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts";
import { shouldDeferBuiltinSwitchesSync } from "../../../src/desktop/ui/features/plugin-kernel/builtinSwitches.ts";
import { normalizeCachedBuiltinSwitches } from "../../../src/desktop/ui/features/plugin-kernel/storage.ts";
import {
  desktopRunnerIdsFor,
  desktopRunnerRootsFor,
  runnerOwnersByRoot,
  sideDockRunnerIdsFor,
  sideDockRunnerRootsFor,
} from "../../../src/desktop/ui/windows/island/slots/runnerManifest.ts";

const BUILTINS_DIR = fileURLToPath(new URL("../../../src/desktop/ui/features/", import.meta.url));
const catalog = JSON.parse(readFileSync(join(BUILTINS_DIR, "builtins.json"), "utf8"));
const ownerByRoot = ownerMapFromCatalog(catalog.plugins);

const plugin = (id, enabled) => ({ id, kind: "builtin", enabled, background: [], config: {} });

test("rootOfPluginPath extracts feature directory names across posix and windows paths", () => {
  assert.equal(rootOfPluginPath("../../../features/agent-status/plugin/island.tsx"), "agent-status");
  assert.equal(rootOfPluginPath("..\\..\\..\\features\\todos\\plugin\\runners.tsx"), "todos");
  assert.equal(rootOfPluginPath("../../../windows/island/slots/builtins.ts"), null);
});

test("ownerMapFromCatalog maps feature roots to their builtins.json plugin ids", () => {
  assert.deepEqual([ownerByRoot.get("agent-status"), ownerByRoot.get("media"), ownerByRoot.get("todos")], ["agents", "music", "todos"]);
  for (const id of ["desktop-widgets", "daily-widgets", "system-widgets", "peripheral-battery", "sync"]) assert.equal(ownerByRoot.get(id), id);
  assert.equal(ownerByRoot.get("plugin-kernel"), undefined);
});

test("shouldLoadBuiltinFeature handles switches, local cache, settled fallback, and core modules", () => {
  const switches = [plugin("todos", true), plugin("music", false), plugin("agents", false)];
  const cached = { todos: true, music: false, agents: false };
  assert.equal(shouldLoadBuiltinFeature(null, null, false), true);
  assert.equal(shouldLoadBuiltinFeature("todos", null, false), false);
  assert.equal(shouldLoadBuiltinFeature("todos", null, false, cached), true);
  assert.equal(shouldLoadBuiltinFeature("music", null, false, cached), false);
  assert.equal(shouldLoadBuiltinFeature("timer", null, false, cached), true);
  assert.equal(shouldLoadBuiltinFeature("music", null, true, cached), false);
  assert.equal(shouldLoadBuiltinFeature("music", null, true, null), true);
  assert.equal(shouldLoadBuiltinFeature("music", null, true), true);
  assert.equal(shouldLoadBuiltinFeature("todos", switches, true, { todos: false }), true);
  assert.equal(shouldLoadBuiltinFeature("music", switches, true, { music: true }), false);
  assert.equal(shouldLoadBuiltinFeature("agents", switches, true), false);
  assert.equal(shouldLoadBuiltinFeature("timer", switches, true), true);
});

test("module with mixed owners loads when any registered owner is builtin or enabled", async () => {
  const calls = [];
  const makeLoader = (name) => async () => {
    calls.push(name);
  };
  const runnerLoader = createBuiltinModuleLoader(
    {
      "../../../features/center-pattern/plugin/runners.tsx": makeLoader("center-pattern:runners"),
      "../../../features/media/plugin/runners.tsx": makeLoader("media:runners"),
    },
    ownerByRoot,
    { ownersByRoot: runnerOwnersByRoot() },
  );
  const islandLoader = createBuiltinModuleLoader(
    {
      "../../../features/center-pattern/plugin/island.tsx": makeLoader("center-pattern:island"),
    },
    ownerByRoot,
  );
  const switches = [plugin("center-pattern", false), plugin("music", false)];

  assert.equal(shouldLoadBuiltinModule(["center-pattern", null], switches, true), true);
  assert.equal(shouldLoadBuiltinModule(["center-pattern"], switches, true), false);

  await runnerLoader.sync(switches, true);
  await islandLoader.sync(switches, true);
  assert.deepEqual(calls, ["center-pattern:runners"]);
  assert.equal(runnerLoader.hasLoaded("center-pattern"), true);
  assert.equal(runnerLoader.hasLoaded("media"), false);
  assert.equal(islandLoader.hasLoaded("center-pattern"), false);
});

test("disabled built-in features are never loaded until re-enabled, while cached main startup skips IPC wait", async () => {
  const calls = [];
  const makeLoader = (name) => async () => {
    calls.push(name);
  };
  const loader = createBuiltinModuleLoader(
    {
      "../../../features/todos/plugin/runners.tsx": makeLoader("todos"),
      "../../../features/media/plugin/runners.tsx": makeLoader("media"),
      "../../../features/agent-status/plugin/runners.tsx": makeLoader("agent-status"),
      "../../../features/plugin-kernel/plugin/runners.tsx": makeLoader("plugin-kernel"),
    },
    ownerByRoot,
    { ownersByRoot: runnerOwnersByRoot() },
  );

  const cached = { todos: true, music: false, agents: false };
  await loader.sync(null, false, undefined, cached);
  assert.deepEqual(calls, ["plugin-kernel", "todos"]);
  assert.equal(loader.hasLoaded("media"), false);
  assert.equal(loader.hasLoaded("agent-status"), false);

  const offList = [plugin("todos", true), plugin("music", false), plugin("agents", false)];
  await loader.sync(offList, true);
  assert.deepEqual(calls, ["plugin-kernel", "todos"]);

  const triedOff = await loader.loadRoot("media", offList, true);
  assert.equal(triedOff, false);
  assert.deepEqual(calls, ["plugin-kernel", "todos"]);

  const turnedOn = [plugin("todos", true), plugin("music", true), plugin("agents", false)];
  await loader.sync(turnedOn, true);
  assert.deepEqual(calls, ["plugin-kernel", "todos", "media"]);
  assert.equal(loader.hasLoaded("media"), true);
  assert.equal(loader.hasLoaded("agent-status"), false);
});

test("indexBuiltinModules sorts records deterministically by feature directory name", () => {
  const noop = async () => undefined;
  const records = indexBuiltinModules(
    {
      "../../../features/todos/plugin/runners.tsx": noop,
      "../../../features/actions/plugin/runners.tsx": noop,
      "../../../features/plugin-kernel/plugin/runners.tsx": noop,
      "../../../features/media/plugin/runners.tsx": noop,
    },
    ownerByRoot,
  );
  assert.deepEqual(records.map((record) => record.root), ["actions", "media", "plugin-kernel", "todos"]);
});

test("window root filters derive from single runner manifests and respect off switches", async () => {
  const calls = [];
  const makeLoader = (name) => async () => {
    calls.push(name);
  };
  const modules = {
    "../../../features/todos/plugin/runners.tsx": makeLoader("todos"),
    "../../../features/calendar/plugin/runners.tsx": makeLoader("calendar"),
    "../../../features/timer/plugin/runners.tsx": makeLoader("timer"),
    "../../../features/agent-status/plugin/runners.tsx": makeLoader("agent-status"),
    "../../../features/messages/plugin/runners.tsx": makeLoader("messages"),
    "../../../features/screenshot/plugin/runners.tsx": makeLoader("screenshot"),
    "../../../features/clipboard/plugin/runners.tsx": makeLoader("clipboard"),
  };

  const switches = [
    plugin("todos", false),
    plugin("calendar", true),
    plugin("timer", true),
    plugin("agents", true),
    plugin("messages", true),
    plugin("screenshot", true),
    plugin("clipboard", true),
  ];

  assert.deepEqual([...desktopRunnerIdsFor(["todos", "next-meeting", "system-status"])].sort(), ["calendar.runner", "todos.runner"]);
  const desktopRoots = desktopRunnerRootsFor(["todos", "next-meeting", "system-status"]);
  assert.deepEqual([...desktopRoots].sort(), ["calendar", "todos"]);

  const desktopLoader = createBuiltinModuleLoader(modules, ownerByRoot);
  await desktopLoader.sync(switches, true, desktopRoots);
  assert.deepEqual(calls, ["calendar"]);

  calls.length = 0;
  assert.deepEqual([...sideDockRunnerIdsFor(["clipboard", "agents"], true)].sort(), ["agent-status.runner", "clipboard.runner", "screenshot.runner"]);
  const sideRoots = sideDockRunnerRootsFor(["clipboard", "agents"], true);
  assert.deepEqual([...sideRoots].sort(), ["agent-status", "clipboard", "screenshot"]);

  const sideDockLoader = createBuiltinModuleLoader(modules, ownerByRoot);
  await sideDockLoader.sync(switches, true, sideRoots);
  assert.deepEqual(calls.sort(), ["agent-status", "clipboard", "screenshot"]);
  assert.equal(sideDockLoader.hasLoaded("messages"), false);
  assert.equal(sideDockLoader.hasLoaded("calendar"), false);
});

test("lazy retry controller recovers from both false returns and rejected loads", async () => {
  let attempts = 0;
  let loaded = false;
  const errors = [];
  const controller = createLazyRetryController(
    async () => {
      attempts += 1;
      if (attempts === 1) return false;
      if (attempts === 2) throw new Error("chunk failed");
      loaded = true;
      return true;
    },
    { isLoaded: () => loaded, onError: (error) => errors.push(error) },
  );

  assert.equal(await controller.attempt(), false);
  assert.equal(controller.inFlight(), false);
  assert.equal(controller.failures(), 1);

  assert.equal(await controller.attempt(), false);
  assert.equal(controller.inFlight(), false);
  assert.equal(controller.failures(), 2);
  assert.equal(errors.length, 1);

  assert.equal(await controller.attempt(), true);
  assert.equal(controller.failures(), 0);
  assert.equal(attempts, 3);

  assert.equal(await controller.attempt(), true);
  assert.equal(attempts, 3);
});

test("waitWithTimeout falls back cleanly when switches IPC stalls and resolves fast when ready", async () => {
  const stalled = new Promise(() => undefined);
  const timedOut = await waitWithTimeout(stalled, 20, null);
  assert.deepEqual(timedOut, { value: null, timedOut: true });

  const fast = await waitWithTimeout(Promise.resolve("ok"), 500, null);
  assert.deepEqual(fast, { value: "ok", timedOut: false });
});

test("cached switch normalization and main-window deferral policy", () => {
  assert.equal(normalizeCachedBuiltinSwitches(null), null);
  assert.equal(normalizeCachedBuiltinSwitches([]), null);
  assert.equal(normalizeCachedBuiltinSwitches({}), null);
  assert.deepEqual(normalizeCachedBuiltinSwitches({ music: false, todos: true, bad: "yes" }), { music: false, todos: true });
  assert.equal(shouldDeferBuiltinSwitchesSync(null, { music: false }), true);
  assert.equal(shouldDeferBuiltinSwitchesSync(null, null), false);
  assert.equal(shouldDeferBuiltinSwitchesSync("settings", { music: false }), false);
  assert.equal(shouldDeferBuiltinSwitchesSync("desktop-widgets", { music: false }), false);
});

function createFakeSwitches(initialCache = null) {
  let plugins = null;
  let settled = false;
  let cached = initialCache;
  const pluginListeners = new Set();
  const readyListeners = new Set();
  const waiters = [];
  const notifyReady = () => {
    for (const resolve of waiters.splice(0)) resolve(plugins);
    for (const listener of readyListeners) listener();
  };
  return {
    source: {
      builtinPlugins: () => plugins,
      builtinSwitchesSettled: () => settled,
      cachedBuiltinSwitches: () => cached,
      subscribeBuiltinPlugins(listener) {
        pluginListeners.add(listener);
        if (plugins) listener(plugins);
        return () => pluginListeners.delete(listener);
      },
      subscribeBuiltinSwitchesReady(listener) {
        readyListeners.add(listener);
        return () => readyListeners.delete(listener);
      },
      whenBuiltinSwitchesReady: () => (settled ? Promise.resolve(plugins) : new Promise((resolve) => waiters.push(resolve))),
    },
    settleTimeout() {
      settled = true;
      notifyReady();
    },
    publish(next) {
      plugins = next;
      settled = true;
      notifyReady();
      for (const listener of pluginListeners) listener(next);
    },
    setCache(next) {
      cached = next;
    },
  };
}

test("watched loader falls back to full load on timeout only when no cache exists, and honors cache when cache exists", async () => {
  const noCache = createFakeSwitches(null);
  const callsNoCache = [];
  const loaderNoCache = createBuiltinModuleLoader(
    {
      "../../../features/media/plugin/side.tsx": async () => { callsNoCache.push("media"); },
      "../../../features/todos/plugin/side.tsx": async () => { callsNoCache.push("todos"); },
    },
    ownerByRoot,
  );
  const watcherNoCache = createWatchedBuiltinLoaderWith([loaderNoCache], noCache.source);
  const pendingNoCache = watcherNoCache.ensure({ useCacheBeforeReady: true });
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.deepEqual(callsNoCache, []);
  noCache.settleTimeout();
  await pendingNoCache;
  assert.deepEqual(callsNoCache, ["media", "todos"]);
  watcherNoCache.dispose();

  const withCache = createFakeSwitches({ music: false, todos: true });
  const callsWithCache = [];
  const loaderWithCache = createBuiltinModuleLoader(
    {
      "../../../features/media/plugin/side.tsx": async () => { callsWithCache.push("media"); },
      "../../../features/todos/plugin/side.tsx": async () => { callsWithCache.push("todos"); },
    },
    ownerByRoot,
  );
  const watcherWithCache = createWatchedBuiltinLoaderWith([loaderWithCache], withCache.source);
  await watcherWithCache.ensure({ useCacheBeforeReady: true });
  assert.deepEqual(callsWithCache, ["todos"]);
  withCache.settleTimeout();
  await new Promise((resolve) => setTimeout(resolve, 15));
  assert.deepEqual(callsWithCache, ["todos"]);
  assert.equal(loaderWithCache.hasLoaded("media"), false);
  watcherWithCache.dispose();
});

test("watched loader retries failed line, side, overlay, and pageless island modules with a cap and skips disabled retries", async () => {
  const switches = createFakeSwitches();
  switches.publish([plugin("todos", true), plugin("music", true), plugin("messages", true), plugin("updater", true)]);
  const counts = { line: 0, side: 0, overlay: 0, island: 0 };
  const lineLoader = createBuiltinModuleLoader(
    {
      "../../../features/todos/plugin/line.tsx": async () => {
        counts.line += 1;
        if (counts.line < 2) throw new Error("line transient");
      },
    },
    ownerByRoot,
  );
  const sideLoader = createBuiltinModuleLoader(
    {
      "../../../features/media/plugin/side.tsx": async () => {
        counts.side += 1;
        throw new Error("side permanent");
      },
    },
    ownerByRoot,
  );
  const overlayLoader = createBuiltinModuleLoader(
    {
      "../../../features/messages/plugin/overlay.tsx": async () => {
        counts.overlay += 1;
        throw new Error("overlay until off");
      },
    },
    ownerByRoot,
  );
  const islandLoader = createBuiltinModuleLoader(
    {
      "../../../features/updater/plugin/island.tsx": async () => {
        counts.island += 1;
        if (counts.island < 3) throw new Error("island transient");
      },
    },
    ownerByRoot,
  );

  const wakeListeners = new Map();
  const watcher = createWatchedBuiltinLoaderWith([lineLoader, sideLoader, overlayLoader, islandLoader], switches.source, {
    retryDelaysMs: [15, 25],
    addWakeListener: (handler) => {
      wakeListeners.set("wake", handler);
      return () => wakeListeners.delete("wake");
    },
  });

  await watcher.ensure();
  assert.equal(counts.line, 1);
  assert.equal(counts.side, 1);
  assert.equal(counts.overlay, 1);
  assert.equal(counts.island, 1);

  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(lineLoader.hasLoaded("todos"), true);
  assert.equal(counts.line, 2);
  assert.equal(islandLoader.hasLoaded("updater"), true);
  assert.equal(counts.island, 3);
  assert.equal(sideLoader.hasLoaded("media"), false);
  assert.equal(counts.side, 3);
  assert.equal(overlayLoader.hasLoaded("messages"), false);
  assert.equal(counts.overlay, 3);

  switches.publish([plugin("todos", true), plugin("music", true), plugin("messages", false), plugin("updater", true)]);
  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(counts.overlay, 3);
  assert.equal(counts.side, 6);

  wakeListeners.get("wake")?.();
  await new Promise((resolve) => setTimeout(resolve, 120));
  assert.equal(counts.side, 9);
  assert.equal(counts.overlay, 3);
  watcher.dispose();
});
