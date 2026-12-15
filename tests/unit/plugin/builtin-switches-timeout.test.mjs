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
  disabledBuiltinIds,
  subscribeBuiltinPlugins,
  subscribeBuiltinSwitchesReady,
  whenBuiltinSwitchesReady,
} = await import("../../../src/desktop/ui/features/plugin-kernel/builtinSwitches.ts");
const {
  createBuiltinModuleLoader,
  createWatchedBuiltinLoaderWith,
} = await import("../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts");

const plugin = (id, enabled) => ({ id, kind: "builtin", enabled, background: [], config: {} });

test("cached startup skips IPC wait, timeout honors cache without full-loading disabled features, and late IPC retracts disabled slots", async () => {
  assert.equal(BUILTIN_SWITCHES_TIMEOUT_MS, 1500);
  const registry = createSlots({ "island.page/v1": {}, "island.line/v1": {} });
  subscribeBuiltinPlugins((list) => registry.setDisabledOwners(disabledBuiltinIds(list)));

  const calls = [];
  const ownerByRoot = new Map([
    ["todos", "todos"],
    ["media", "music"],
    ["agent-status", "agents"],
  ]);
  const lineLoader = createBuiltinModuleLoader(
    {
      "../../../features/todos/plugin/line.tsx": async () => {
        calls.push("todos");
        registry.add("island.line/v1", { id: "todos.title", component: () => null }, "todos", { external: false });
      },
      "../../../features/media/plugin/line.tsx": async () => {
        calls.push("media");
        registry.add("island.line/v1", { id: "media.lyric", component: () => null }, "music", { external: false });
      },
      "../../../features/agent-status/plugin/line.tsx": async () => {
        calls.push("agent-status");
        registry.add("island.line/v1", { id: "agent-status.session", component: () => null }, "agents", { external: false });
      },
    },
    ownerByRoot,
  );

  const watcher = createWatchedBuiltinLoaderWith([lineLoader], {
    builtinPlugins,
    builtinSwitchesSettled,
    cachedBuiltinSwitches,
    subscribeBuiltinPlugins,
    subscribeBuiltinSwitchesReady,
    whenBuiltinSwitchesReady: () => whenBuiltinSwitchesReady(40),
  });

  await watcher.ensure({ useCacheBeforeReady: true });
  assert.deepEqual(calls, ["todos"]);
  assert.equal(builtinSwitchesSettled(), false);
  assert.equal(builtinPlugins(), null);

  const timedOutResult = await whenBuiltinSwitchesReady(40);
  assert.equal(timedOutResult, null);
  assert.equal(builtinSwitchesSettled(), true);
  await new Promise((resolve) => setTimeout(resolve, 25));
  assert.deepEqual(calls, ["todos"]);
  assert.equal(lineLoader.hasLoaded("media"), false);
  assert.equal(lineLoader.hasLoaded("agent-status"), false);

  assert.equal(typeof resolvePlugins, "function");
  resolvePlugins([plugin("todos", false), plugin("music", false), plugin("agents", true)]);
  await new Promise((resolve) => setTimeout(resolve, 30));

  assert.deepEqual(registry.items("island.line/v1").map((item) => item.id), ["agent-status.session"]);
  assert.equal(lineLoader.hasLoaded("agent-status"), true);
  assert.equal(lineLoader.hasLoaded("media"), false);
  watcher.dispose();
});
