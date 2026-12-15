import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";
import {
  collectStartupLucideIconGroups,
  createManualChunks,
  pluginBundlesPlugin,
} from "../../../scripts/vite/plugin-bundles.mjs";
import { createBuiltinModuleLoader, ownerMapFromCatalog } from "../../../src/desktop/ui/features/plugin-kernel/builtinSlotLoader.ts";

const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));
const catalog = JSON.parse(readFileSync(join(REPO_ROOT, "src/desktop/ui/features/builtins.json"), "utf8"));
const defaultOffRoots = catalog.plugins.filter((plugin) => plugin.defaultOff).map((plugin) => plugin.root);

test("pluginBundlesPlugin groups default-ON island slots and keeps defaultOff and media separate", () => {
  const plugin = pluginBundlesPlugin();
  plugin.configResolved({ root: REPO_ROOT });

  const indexId = plugin.resolveId("virtual:fuyu-island-bundles");
  const defaultId = plugin.resolveId("virtual:fuyu-island-default");
  const mediaId = plugin.resolveId("virtual:fuyu-island-bundle/media");
  assert.ok(indexId && defaultId && mediaId);

  const indexCode = plugin.load(indexId);
  const defaultCode = plugin.load(defaultId);
  const mediaCode = plugin.load(mediaId);

  const preloadedMatch = /export const preloadedIslandRoots = (\[.*?\]);/.exec(indexCode);
  assert.ok(preloadedMatch);
  const preloaded = JSON.parse(preloadedMatch[1]);

  assert.equal(preloaded.includes("center-pattern"), true);
  assert.equal(preloaded.includes("todos"), true);
  assert.equal(preloaded.includes("daily-widgets"), true);
  assert.equal(preloaded.includes("system-widgets"), true);
  assert.equal(preloaded.includes("peripheral-battery"), true);
  assert.equal(preloaded.includes("desktop-widgets"), false);
  assert.equal(preloaded.includes("sync"), false);
  assert.equal(preloaded.includes("island-bridge"), false);
  assert.equal(preloaded.includes("media"), false);
  for (const root of defaultOffRoots) {
    if (root === "center-pattern") continue;
    assert.equal(preloaded.includes(root), false, `defaultOff root ${root} must not be preloaded`);
    assert.equal(defaultCode.includes(`/features/${root}/plugin/`), false, `defaultOff root ${root} must not be in default bundle`);
  }
  assert.equal(defaultCode.includes("/features/media/plugin/"), false);
  assert.equal(mediaCode.includes("/features/media/plugin/island.tsx"), true);
  assert.equal(mediaCode.includes("/features/media/plugin/runners.tsx"), true);
});

test("pluginBundlesPlugin groups shared default-ON settings and isolates defaultOff and page-only settings", () => {
  const plugin = pluginBundlesPlugin();
  plugin.configResolved({ root: REPO_ROOT });

  const indexId = plugin.resolveId("virtual:fuyu-settings-bundles");
  const defaultId = plugin.resolveId("virtual:fuyu-settings-default");
  assert.ok(indexId && defaultId);

  const indexCode = plugin.load(indexId);
  const defaultCode = plugin.load(defaultId);

  assert.equal(indexCode.includes("virtual:fuyu-settings-default"), true);
  for (const root of ["actions", "ai-services", "file-shelf", "media", "sync", "claude-usage", "cc-connect", "local-api"]) {
    assert.equal(defaultCode.includes(`/features/${root}/plugin/settings.tsx`), false, `${root} settings must stay separate`);
    assert.equal(indexCode.includes(`virtual:fuyu-settings-bundle/${root}`), true, `${root} settings must route to its own bundle`);
  }
});

test("collectStartupLucideIconGroups keeps shared and island icon sets disjoint and excludes icon barrel", () => {
  const { shared, island } = collectStartupLucideIconGroups(REPO_ROOT);
  assert.ok(shared.size > 0);
  assert.ok(island.size > 0);
  for (const icon of shared) {
    assert.equal(island.has(icon), false, `icon ${icon} must not appear in both shared and island groups`);
  }

  const manualChunks = createManualChunks(REPO_ROOT);
  assert.equal(
    manualChunks("/repo/node_modules/lucide-react/dist/esm/createLucideIcon.mjs"),
    "lucide-shared-icons",
  );
  assert.equal(
    manualChunks("/repo/node_modules/lucide-react/dist/esm/shared/src/utils.mjs"),
    "lucide-shared-icons",
  );
  assert.equal(
    manualChunks("/repo/node_modules/lucide-react/dist/esm/icons/index.mjs"),
    undefined,
  );
});

test("BuiltinModuleLoader.markLoaded skips dynamic import for preloaded roots while still gating others", async () => {
  const calls = [];
  const loader = createBuiltinModuleLoader(
    {
      "../../../features/todos/plugin/island.tsx": async () => {
        calls.push("todos");
      },
      "../../../features/media/plugin/island.tsx": async () => {
        calls.push("media");
      },
      "../../../features/claude-usage/plugin/island.tsx": async () => {
        calls.push("claude-usage");
      },
    },
    ownerMapFromCatalog(catalog.plugins),
  );

  loader.markLoaded(["todos", "non-existent"]);
  assert.equal(loader.hasLoaded("todos"), true);
  assert.equal(loader.hasLoaded("media"), false);

  const switches = [
    { id: "todos", kind: "builtin", enabled: true, background: [], config: {} },
    { id: "music", kind: "builtin", enabled: false, background: [], config: {} },
    { id: "claude-usage", kind: "builtin", enabled: false, background: [], config: {} },
  ];
  await loader.sync(switches, true);
  assert.deepEqual(calls, []);

  await loader.sync(
    switches.map((item) => (item.id === "music" ? { ...item, enabled: true } : item)),
    true,
  );
  assert.deepEqual(calls, ["media"]);
});
