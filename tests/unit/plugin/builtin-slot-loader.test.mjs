import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import test from "node:test";
import {
  createBuiltinModuleLoader,
  desktopRunnerRootsFor,
  ownerMapFromCatalog,
  rootOfPluginPath,
  shouldLoadBuiltinFeature,
  sideDockRunnerRootsFor,
} from "../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts";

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
  assert.equal(ownerByRoot.get("agent-status"), "agents");
  assert.equal(ownerByRoot.get("media"), "music");
  assert.equal(ownerByRoot.get("todos"), "todos");
  assert.equal(ownerByRoot.get("daily-widgets"), undefined);
});

test("shouldLoadBuiltinFeature blocks disabled plugins and waits before switches settle", () => {
  const switches = [plugin("todos", true), plugin("music", false), plugin("agents", false)];
  assert.equal(shouldLoadBuiltinFeature(null, null, false), true);
  assert.equal(shouldLoadBuiltinFeature("todos", null, false), false);
  assert.equal(shouldLoadBuiltinFeature("todos", null, true), true);
  assert.equal(shouldLoadBuiltinFeature("todos", switches, true), true);
  assert.equal(shouldLoadBuiltinFeature("music", switches, true), false);
  assert.equal(shouldLoadBuiltinFeature("agents", switches, true), false);
  assert.equal(shouldLoadBuiltinFeature("timer", switches, true), true);
});

test("disabled built-in features are never loaded until re-enabled, while enabled and core modules load once", async () => {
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
  );

  await loader.sync(null, false);
  assert.deepEqual(calls, ["plugin-kernel"]);

  const offList = [plugin("todos", true), plugin("music", false), plugin("agents", false)];
  await loader.sync(offList, true);
  assert.deepEqual(calls, ["plugin-kernel", "todos"]);
  assert.equal(loader.hasLoaded("media"), false);
  assert.equal(loader.hasLoaded("agent-status"), false);

  const triedOff = await loader.loadRoot("media", offList, true);
  assert.equal(triedOff, false);
  assert.deepEqual(calls, ["plugin-kernel", "todos"]);

  await loader.sync(offList, true);
  assert.deepEqual(calls, ["plugin-kernel", "todos"]);

  const turnedOn = [plugin("todos", true), plugin("music", true), plugin("agents", false)];
  await loader.sync(turnedOn, true);
  assert.deepEqual(calls, ["plugin-kernel", "todos", "media"]);
  assert.equal(loader.hasLoaded("media"), true);
  assert.equal(loader.hasLoaded("agent-status"), false);
});

test("window root filters only load features needed by desktop widgets or side dock and still respect off switches", async () => {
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

  const desktopLoader = createBuiltinModuleLoader(modules, ownerByRoot);
  const switches = [
    plugin("todos", false),
    plugin("calendar", true),
    plugin("timer", true),
    plugin("agents", true),
    plugin("messages", true),
    plugin("screenshot", true),
    plugin("clipboard", true),
  ];

  const desktopRoots = desktopRunnerRootsFor(["todos", "next-meeting", "system-status"]);
  assert.deepEqual([...desktopRoots].sort(), ["calendar", "todos"]);
  await desktopLoader.sync(switches, true, desktopRoots);
  assert.deepEqual(calls, ["calendar"]);

  calls.length = 0;
  const sideDockLoader = createBuiltinModuleLoader(modules, ownerByRoot);
  const sideRoots = sideDockRunnerRootsFor(["clipboard", "agents"], true);
  assert.deepEqual([...sideRoots].sort(), ["agent-status", "clipboard", "screenshot"]);
  await sideDockLoader.sync(switches, true, sideRoots);
  assert.deepEqual(calls.sort(), ["agent-status", "clipboard", "screenshot"]);
  assert.equal(sideDockLoader.hasLoaded("messages"), false);
  assert.equal(sideDockLoader.hasLoaded("calendar"), false);
});

test("failed module load can be retried after reporting the error", async () => {
  let attempts = 0;
  const errors = [];
  const loader = createBuiltinModuleLoader(
    {
      "../../../features/timer/plugin/runners.tsx": async () => {
        attempts += 1;
        if (attempts === 1) throw new Error("network");
      },
    },
    ownerByRoot,
    { onError: (root, error) => errors.push([root, error]) },
  );

  const switches = [plugin("timer", true)];
  await loader.sync(switches, true);
  assert.equal(attempts, 1);
  assert.equal(errors.length, 1);
  assert.equal(loader.hasLoaded("timer"), false);

  await loader.sync(switches, true);
  assert.equal(attempts, 2);
  assert.equal(loader.hasLoaded("timer"), true);
});
