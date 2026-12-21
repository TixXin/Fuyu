import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  MIGRATION_WATCHDOG_MS,
  readMigrationState,
  runStage1Validation,
} from "../../../packages/plugin-base/src/host/builtin-migration.mjs";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { check, installPackage, pack } from "../../../packages/plugin-cli/src/index.mjs";
import { review } from "../../../packages/plugin-review/src/index.mjs";
import { fuyuDesktopWidgetsV1, messagesV1 } from "../../../packages/plugin-services/src/index.mjs";

const REPO_ROOT = fileURLToPath(new URL("../../..", import.meta.url));
const BASE_DIR = join(REPO_ROOT, "plugins/v3/official/base-desktop-widgets");
const WEATHER_DIR = join(REPO_ROOT, "plugins/v3/official/weather");
const BUILTINS_SRC = join(REPO_ROOT, "src/desktop/ui/features");
const APP_VERSION = JSON.parse(readFileSync(join(REPO_ROOT, "package.json"), "utf8")).version;

const scratch = mkdtempSync(join(tmpdir(), "fuyu-base-dw-e2e-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function collectFiles(dir) {
  const out = [];
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name === "node_modules") continue;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) out.push(...collectFiles(full));
    else if (entry.isFile()) out.push(full);
  }
  return out;
}

function createControlledClock(initialMs = 1_700_000_000_000) {
  let current = initialMs;
  let nextId = 1;
  const timers = new Map();
  return {
    now: () => current,
    setTimeout(fn, ms) {
      const id = nextId++;
      timers.set(id, { fn, due: current + Math.max(0, Number(ms) || 0) });
      return { id, unref() {} };
    },
    clearTimeout(handle) {
      const id = typeof handle === "object" && handle !== null ? handle.id : handle;
      timers.delete(id);
    },
    async advance(ms) {
      current += ms;
      while (true) {
        const ready = [...timers.entries()]
          .filter(([, item]) => item.due <= current)
          .sort((a, b) => a[1].due - b[1].due);
        if (ready.length === 0) break;
        for (const [id, item] of ready) {
          timers.delete(id);
          item.fn();
        }
        await new Promise((resolve) => setImmediate(resolve));
      }
    },
  };
}

function makeMockKernelRpc(initialRaw) {
  let storedRaw = initialRaw;
  let version = 1;
  let displays = [
    {
      id: "0:1920x1080@0,0", monitorKey: "0,0:1920x1080", name: "Primary", primary: true,
      bounds: { x: 0, y: 0, width: 1920, height: 1080 }, workArea: { x: 0, y: 0, width: 1920, height: 1040 },
      scaleFactor: 1, logicalWorkWidth: 1920, logicalWorkHeight: 1040,
    },
    {
      id: "1:2560x1440@1920,0", monitorKey: "1920,0:2560x1440", name: "Secondary", primary: false,
      bounds: { x: 1920, y: 0, width: 2560, height: 1440 }, workArea: { x: 1920, y: 0, width: 2560, height: 1400 },
      scaleFactor: 1.25, logicalWorkWidth: 2048, logicalWorkHeight: 1120,
    },
  ];
  const hostListeners = new Map();
  let ownedWidgets = {};

  return {
    getRaw: () => storedRaw,
    getOwnedWidgets: () => ownedWidgets,
    setDisplays: (next) => { displays = next; },
    handle(event, fn) {
      hostListeners.set(event, fn);
      return () => hostListeners.delete(event);
    },
    notify() {},
    emitToHost(event, payload) {
      hostListeners.get(event)?.(payload);
    },
    async call(method, params = {}) {
      if (method === "builtins.follow") return { stale: false, switches: {} };
      if (method === "builtins.migrationSync") return true;
      if (method === "desktopWidgets.state") {
        return {
          raw: storedRaw,
          version,
          bootstrapping: false,
          supported: true,
          open: true,
          visible: true,
          builtinEnabled: true,
          displays,
        };
      }
      if (method === "desktopWidgets.syncOwnedWidgets") {
        ownedWidgets = params?.ownedWidgets ?? {};
        return true;
      }
      if (method === "desktopWidgets.grantStatus" || method === "desktopWidgets.ensureAddGrant") {
        return { granted: true, status: "granted", requestId: null, retryAfterMs: null };
      }
      if (method === "desktopWidgets.mutate") {
        if (params.before !== undefined && params.before !== null && params.before !== storedRaw) {
          return { conflict: true, current: storedRaw, version };
        }
        storedRaw = params.after;
        version += 1;
        return { conflict: false, current: storedRaw, version };
      }
      return null;
    },
  };
}

let cachedPacks = null;
async function ensurePackedPackages() {
  if (cachedPacks) return cachedPacks;
  const basePack = await pack(BASE_DIR, {
    official: true,
    outDir: join(scratch, "built", "base-desktop-widgets"),
    packDir: join(scratch, "packed", "base-desktop-widgets"),
  });
  const weatherPack = await pack(WEATHER_DIR, {
    official: true,
    outDir: join(scratch, "built", "weather"),
    packDir: join(scratch, "packed", "weather"),
  });
  cachedPacks = { basePack, weatherPack };
  return cachedPacks;
}

test("@fuyu/base-desktop-widgets contains zero ctx.rust calls and passes strict check, pack, and review", async () => {
  const sourceFiles = collectFiles(join(BASE_DIR, "src"));
  assert.ok(sourceFiles.length >= 6);
  for (const file of sourceFiles) {
    const content = readFileSync(file, "utf8");
    assert.equal(/\bctx\s*\.\s*rust\b|\.\s*rust\s*\.\s*(?:call|on)\b/.test(content), false, `${file} must not call ctx.rust`);
  }

  const checkResult = await check(BASE_DIR, { official: true, allowExperimental: false, strict: true });
  assert.deepEqual(checkResult.errors, [], `strict check errors: ${JSON.stringify(checkResult.errors)}`);

  const { basePack } = await ensurePackedPackages();
  assert.equal(existsSync(join(BASE_DIR, "dist")), false);
  assert.equal(existsSync(join(BASE_DIR, "build")), false);
  assert.deepEqual(basePack.manifest.fuyu.nodeApis, ["crypto", "fs", "path"]);

  for (const distFile of collectFiles(join(basePack.outDir, "dist"))) {
    if (!distFile.endsWith(".js")) continue;
    const builtJs = readFileSync(distFile, "utf8");
    assert.equal(/\bctx\s*\.\s*rust\b/.test(builtJs), false, `built ${distFile} must not reference ctx.rust`);
  }

  const report = review({ oldDir: null, newDir: BASE_DIR, newBuilt: basePack.outDir });
  assert.notEqual(report.tier, "red");
  assert.deepEqual(report.findings.filter((f) => f.tier === "red"), []);
  assert.deepEqual(report.summary.network.undeclared, []);
});

test("Stage 1 -> Stage 2 upgrade preserves multi-display layout/materials and @fuyu/base-desktop-widgets handles @fuyu/weather add/update/remove + presets", async () => {
  const { basePack, weatherPack } = await ensurePackedPackages();
  const hostDir = join(scratch, "upgrade-host");
  mkdirSync(join(hostDir, "data", "desktop-widgets"), { recursive: true });

  const legacySalt = "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90";
  writeFileSync(join(hostDir, "data", "desktop-widgets", "display-id-salt"), `${legacySalt}\n`);
  writeFileSync(join(hostDir, "plugins.yml"), "- id: desktop-widgets\n");

  const legacyLayout = JSON.stringify({
    enabled: true,
    monitorKey: "0,0:1920x1080",
    locked: false,
    opacity: 78,
    widgets: [
      { id: "todos", size: "m", x: 1568, y: 32, monitorKey: "0,0:1920x1080", appearance: { material: "liquid-glass", opacity: 68, blur: 20 } },
      { id: "system-status", size: "s", x: 1808, y: 48, monitorKey: "1920,0:2560x1440", appearance: { material: "solid", opacity: 90 } },
    ],
  });

  installPackage(basePack.file, { dir: hostDir, source: "market", official: true, expectedSha256: basePack.sha256 });
  installPackage(weatherPack.file, { dir: hostDir, source: "market", official: true, expectedSha256: weatherPack.sha256 });

  const consumerDir = join(scratch, "weather-card-dev");
  mkdirSync(join(consumerDir, "dist"), { recursive: true });
  writeFileSync(
    join(consumerDir, "package.json"),
    JSON.stringify({
      name: "@test/weather-card",
      version: "1.0.0",
      type: "module",
      author: "test",
      license: "MIT",
      repository: "github:test/weather-card",
      engines: { fuyu: ">=0.3.18-beta.3" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "天气卡片", en: "Weather card" },
        description: { "zh-CN": "测试桌面组件服务调用", en: "Tests desktop widgets service calls" },
        icon: "icon.svg",
        categories: ["utilities"],
        host: "dist/host.js",
        experimental: ["fuyu.desktop-widgets/v1"],
        inject: { required: ["fuyu.desktop-widgets/v1"] },
        desktopWidgets: { defaultSize: "m", widgets: ["weather-live"] },
      },
    }),
  );
  writeFileSync(join(consumerDir, "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"/>\n');
  writeFileSync(
    join(consumerDir, "dist", "host.js"),
    'export const name = "@test/weather-card";\nexport const inject = ["fuyu.desktop-widgets/v1"];\nexport function apply() {}\n',
  );
  writeFileSync(
    join(hostDir, "plugins.yml"),
    `${readFileSync(join(hostDir, "plugins.yml"), "utf8")}- id: "@test/weather-card"\n  source: dev\n  path: ${JSON.stringify(consumerDir)}\n`,
  );

  const specOf = (stage) => ({
    "desktop-widgets": {
      target: "@fuyu/base-desktop-widgets",
      stage,
      requiredServices: ["fuyu.desktop-widgets/v1"],
    },
  });

  const stage1 = runStage1Validation({ dir: hostDir, specs: specOf(1), layoutRaw: legacyLayout });
  assert.equal(stage1["desktop-widgets"].phase, "stage1-verified");
  assert.equal(stage1["desktop-widgets"].activeOwner, "desktop-widgets");

  const rpc = makeMockKernelRpc(legacyLayout);

  const host = await startHost({
    dir: hostDir,
    builtins: BUILTINS_SRC,
    appVersion: APP_VERSION,
    rpc,
    enableWorkerPool: false,
    fetchImpl: async () => new Response("{}", { status: 503 }),
    migrationSpecs: specOf(2),
  });

  let extraMsgProvider = null;
  try {
    if (!host.services().some((s) => s.name === "messages/v1")) {
      extraMsgProvider = host.ctx.services.provide(messagesV1, {
        sources: async () => ({ sources: [] }),
        notify: async () => ({ id: "m1" }),
        clear: async () => {},
      });
    }
    await host.settle();

    const migState = readMigrationState(hostDir);
    assert.equal(
      migState.entries["desktop-widgets"].phase,
      "stage2-active",
      `migState=${JSON.stringify(migState.entries["desktop-widgets"])} status=${JSON.stringify(host.status().filter((s) => s.id.includes("desktop-widgets") || s.id.includes("weather")))}`,
    );
    assert.equal(migState.entries["desktop-widgets"].activeOwner, "@fuyu/base-desktop-widgets");
    assert.equal(
      readFileSync(join(hostDir, "data", "@fuyu", "base-desktop-widgets", "display-id-salt"), "utf8").trim(),
      legacySalt,
    );

    const svcOwner = host.services().find((s) => s.name === "fuyu.desktop-widgets/v1");
    assert.equal(svcOwner?.plugin, "@fuyu/base-desktop-widgets");
    assert.equal(host.slotPoints()["desktop.widget/v1"]?.owner, "@fuyu/base-desktop-widgets");

    const baseStatus = await host.ctx.clients.call("@fuyu/base-desktop-widgets", "getState");
    assert.equal(baseStatus.settings.opacity, 78);
    assert.equal(baseStatus.settings.widgets.length, 2);
    assert.equal(baseStatus.settings.widgets[0].appearance?.material, "liquid-glass");
    assert.equal(baseStatus.settings.widgets[1].monitorKey, "1920,0:2560x1440");

    await host.ctx.clients.call(
      "@fuyu/base-desktop-widgets",
      "syncSlotOwners",
      { owners: { "@fuyu/weather": ["weather"] } },
      "desktop",
    );
    const withWeatherCatalog = await host.ctx.clients.call("@fuyu/base-desktop-widgets", "getState");
    assert.ok(withWeatherCatalog.externalWidgets.some((w) => w.id === "weather" && w.pluginId === "@fuyu/weather"));
    const afterWeatherToggle = await host.ctx.clients.call("@fuyu/base-desktop-widgets", "toggleWidget", {
      widgetId: "weather",
      pluginId: "@fuyu/weather",
      enabled: true,
    });
    assert.ok(afterWeatherToggle.settings.widgets.some((w) => w.id === "weather" && w.pluginId === "@fuyu/weather"));

    const cardEvents = [];
    const consumerEntry = [...host.ctx.loader.entries()].find((e) => e.options?.id === "@test/weather-card");
    assert.ok(consumerEntry?.innerFiber, "@test/weather-card entry must be loaded");
    const cardClient = consumerEntry.innerFiber.ctx.services.get(fuyuDesktopWidgetsV1);
    const offAdd = cardClient.on("instanceAdded", (ev) => cardEvents.push(["added", ev]));
    const offChange = cardClient.on("instanceChanged", (ev) => cardEvents.push(["changed", ev]));
    const offRemove = cardClient.on("instanceRemoved", (ev) => cardEvents.push(["removed", ev]));

    const added = await cardClient.add({ widgetId: "weather-live", size: "m", config: { unit: "c" } });
    assert.equal(added.placed, true);
    assert.equal(added.instance.widgetId, "weather-live");
    assert.equal(added.instance.ownerPlugin, "@test/weather-card");

    const listedForConsumer = await cardClient.list();
    assert.deepEqual(listedForConsumer.instances.map((i) => i.widgetId), ["weather-live"]);

    const updated = await cardClient.update({
      instanceId: added.instanceId,
      config: { unit: "f" },
      bounds: { x: 64, y: 64 },
    });
    assert.equal(updated.updated, true);
    assert.deepEqual(updated.instance.config, { unit: "f" });

    await host.ctx.clients.call("@fuyu/base-desktop-widgets", "savePreset", { name: "DualScreen" });
    const afterPresetSave = await host.ctx.clients.call("@fuyu/base-desktop-widgets", "getState");
    assert.equal(afterPresetSave.presets.length, 1);

    const removed = await cardClient.remove({ instanceId: added.instanceId });
    assert.deepEqual(removed, { removed: true });

    offAdd();
    offChange();
    offRemove();

    assert.ok(cardEvents.some(([t, ev]) => t === "added" && ev.widgetId === "weather-live"));
    assert.ok(cardEvents.some(([t, ev]) => t === "changed" && ev.change === "config"));
    assert.ok(cardEvents.some(([t, ev]) => t === "removed" && ev.widgetId === "weather-live"));

    const restored = await host.ctx.clients.call("@fuyu/base-desktop-widgets", "applyPreset", {
      id: afterPresetSave.presets[0].id,
    });
    assert.equal(restored.settings.widgets.length, 4);
  } finally {
    await extraMsgProvider?.dispose();
    await host.stop();
  }

  writeFileSync(
    join(hostDir, "packages", "@fuyu", "base-desktop-widgets", "dist", "host.js"),
    "export function apply() {}\n",
  );
  const clock = createControlledClock();
  const rollbackHost = await startHost({
    dir: hostDir,
    builtins: BUILTINS_SRC,
    appVersion: APP_VERSION,
    rpc,
    enableWorkerPool: false,
    fetchImpl: async () => new Response("{}", { status: 503 }),
    migrationSpecs: specOf(2),
    migrationClock: clock,
  });
  try {
    await rollbackHost.settle();
    await clock.advance(MIGRATION_WATCHDOG_MS);
    await rollbackHost.settle();
    const rolledState = readMigrationState(hostDir);
    assert.equal(rolledState.entries["desktop-widgets"].phase, "rolled-back");
    assert.equal(rolledState.entries["desktop-widgets"].activeOwner, "desktop-widgets");
    const ownerAfterRollback = rollbackHost.services().find((s) => s.name === "fuyu.desktop-widgets/v1");
    assert.equal(ownerAfterRollback?.plugin, "desktop-widgets");
  } finally {
    await rollbackHost.stop();
  }
});
