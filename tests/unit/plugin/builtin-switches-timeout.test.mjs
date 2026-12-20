import assert from "node:assert/strict";
import { test } from "node:test";
import { createSlots } from "../../../packages/plugin-base/src/client/slots.mjs";
import { BUILTIN_SWITCHES_CACHE_KEY } from "../../../src/desktop/ui/features/plugin-kernel/storage.ts";

const storageMap = new Map();
globalThis.localStorage = {
  getItem: (key) => (storageMap.has(key) ? storageMap.get(key) : null),
  setItem: (key, value) => {
    storageMap.set(key, String(value));
  },
  removeItem: (key) => {
    storageMap.delete(key);
  },
};

let resolvePlugins = null;
const eventListeners = new Map();
globalThis.window = {
  localStorage: globalThis.localStorage,
  addEventListener: (type, handler) => {
    const set = eventListeners.get(type) ?? new Set();
    set.add(handler);
    eventListeners.set(type, set);
  },
  removeEventListener: (type, handler) => {
    eventListeners.get(type)?.delete(handler);
  },
  __TAURI_INTERNALS__: {
    transformCallback: () => 1,
    invoke: async (cmd) => {
      if (cmd === "get_builtin_plugins") {
        return new Promise((resolve) => {
          resolvePlugins = resolve;
        });
      }
      return 1;
    },
  },
};

storageMap.set(BUILTIN_SWITCHES_CACHE_KEY, JSON.stringify({ music: false, todos: true, agents: false }));

const {
  BUILTIN_SWITCHES_TIMEOUT_MS,
  builtinPlugins,
  builtinSwitchesSettled,
  cachedBuiltinSwitches,
  cachedDisabledBuiltinIds,
  subscribeBuiltinPlugins,
  subscribeBuiltinSwitchesReady,
  whenBuiltinSwitchesReady,
} = await import("../../../src/desktop/ui/features/plugin-kernel/builtinSwitches.ts");
const { followBuiltinSwitches } = await import("../../../src/desktop/ui/features/plugin-kernel/slots.ts");
const {
  createBuiltinModuleLoader,
  createWatchedBuiltinLoaderWith,
} = await import("../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts");

const plugin = (id, enabled) => ({ id, kind: "builtin", enabled, background: [], config: {} });

test("secondary window cached first frame skips IPC wait, treats missing defaultOff keys as disabled, and reconciles when real switches arrive", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  assert.equal(BUILTIN_SWITCHES_TIMEOUT_MS, 1500);
  assert.equal(cachedDisabledBuiltinIds().includes("claude-usage"), true);
  const registry = createSlots({ "island.page/v1": {}, "island.widget/v1": {} });
  registry.add("island.page/v1", { id: "music", component: () => null }, "music", { external: false });
  registry.add("island.page/v1", { id: "agents", component: () => null }, "agents", { external: false });
  registry.add("island.page/v1", { id: "ask", component: () => null }, "ask", { external: false });
  registry.add("island.page/v1", { id: "todo", component: () => null }, "todos", { external: false });
  followBuiltinSwitches(registry);
  assert.deepEqual(registry.items("island.page/v1").map((item) => item.id), ["todo"]);

  const calls = [];
  const ownerByRoot = new Map([
    ["todos", "todos"],
    ["media", "music"],
    ["agent-status", "agents"],
    ["claude-usage", "claude-usage"],
  ]);
  const widgetLoader = createBuiltinModuleLoader(
    {
      "../../../features/todos/plugin/widget.tsx": async () => {
        calls.push("todos");
        registry.add("island.widget/v1", { id: "todos.card", component: () => null }, "todos", { external: false });
      },
      "../../../features/media/plugin/widget.tsx": async () => {
        calls.push("media");
        registry.add("island.widget/v1", { id: "media.card", component: () => null }, "music", { external: false });
      },
      "../../../features/agent-status/plugin/widget.tsx": async () => {
        calls.push("agent-status");
        registry.add("island.widget/v1", { id: "agents.card", component: () => null }, "agents", { external: false });
      },
      "../../../features/claude-usage/plugin/widget.tsx": async () => {
        calls.push("claude-usage");
        registry.add("island.widget/v1", { id: "claude-usage.card", component: () => null }, "claude-usage", { external: false });
      },
    },
    ownerByRoot,
    { defaultOffIds: new Set(["claude-usage"]) },
  );

  const watcher = createWatchedBuiltinLoaderWith([widgetLoader], {
    builtinPlugins,
    builtinSwitchesSettled,
    cachedBuiltinSwitches,
    subscribeBuiltinPlugins,
    subscribeBuiltinSwitchesReady,
    whenBuiltinSwitchesReady: () => whenBuiltinSwitchesReady(BUILTIN_SWITCHES_TIMEOUT_MS),
  });

  await watcher.ensure();
  assert.deepEqual(calls, ["todos"]);
  assert.deepEqual(registry.items("island.widget/v1").map((item) => item.id), ["todos.card"]);
  assert.equal(builtinSwitchesSettled(), false);
  assert.equal(builtinPlugins(), null);

  const pendingReady = whenBuiltinSwitchesReady(BUILTIN_SWITCHES_TIMEOUT_MS);
  t.mock.timers.tick(BUILTIN_SWITCHES_TIMEOUT_MS);
  const timedOutResult = await pendingReady;
  assert.equal(timedOutResult, null);
  assert.equal(builtinSwitchesSettled(), true);
  await watcher.whenIdle();
  assert.deepEqual(calls, ["todos"]);
  assert.equal(widgetLoader.hasLoaded("media"), false);
  assert.equal(widgetLoader.hasLoaded("agent-status"), false);
  assert.equal(widgetLoader.hasLoaded("claude-usage"), false);

  assert.equal(typeof resolvePlugins, "function");
  const nextPublished = new Promise((resolve) => {
    const off = subscribeBuiltinPlugins((list) => {
      if (!list) return;
      off();
      resolve(list);
    });
  });
  resolvePlugins([plugin("todos", false), plugin("music", false), plugin("agents", true), plugin("ask", true), plugin("claude-usage", true)]);
  await nextPublished;
  await watcher.whenIdle();

  assert.deepEqual(registry.items("island.page/v1").map((item) => item.id), ["agents", "ask"]);
  assert.deepEqual(registry.items("island.widget/v1").map((item) => item.id), ["agents.card", "claude-usage.card"]);
  assert.equal(widgetLoader.hasLoaded("agent-status"), true);
  assert.equal(widgetLoader.hasLoaded("claude-usage"), true);
  assert.equal(widgetLoader.hasLoaded("media"), false);
  watcher.dispose();
});
