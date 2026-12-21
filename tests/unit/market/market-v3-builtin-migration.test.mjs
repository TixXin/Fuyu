import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import {
  holdBuiltins,
  readMigrationState,
  releaseBuiltins,
  writeMigrationState,
} from "../../../packages/plugin-base/src/host/builtin-migration.mjs";
import {
  attachStage1MigrationSnapshot,
  markMigrationTargetUninstalled,
  readStage1MigrationTargets,
  reconcileBuiltinMigrationsFromMarket,
} from "../../../src/desktop/ui/features/updater/host/builtinMigrationSync.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-updater-migration-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

function writeFakeInstalled(pluginsDir, id = "@fuyu/base-desktop-widgets", version = "1.0.0") {
  const pkgDir = join(pluginsDir, "packages", "@fuyu", "base-desktop-widgets");
  mkdirSync(join(pkgDir, "dist"), { recursive: true });
  mkdirSync(join(pkgDir, "assets"), { recursive: true });
  writeFileSync(join(pkgDir, "assets", "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"/>\n');
  writeFileSync(
    join(pkgDir, "package.json"),
    JSON.stringify({
      name: id,
      version,
      type: "module",
      license: "MIT",
      repository: "https://github.com/TixXin/fuyu",
      engines: { fuyu: ">=0.3.19-beta.6" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "桌面组件基座", en: "Desktop Widgets Base" },
        description: { "zh-CN": "基座", en: "Base" },
        icon: "assets/icon.svg",
        categories: ["utilities"],
        platforms: ["windows", "macos"],
        host: "dist/host.js",
        provides: ["fuyu.desktop-widgets/v1"],
      },
    }),
  );
  writeFileSync(join(pkgDir, "dist", "host.js"), "export function apply() {}\n");
  const yml = join(pluginsDir, "plugins.yml");
  const current = readFileSync(yml, "utf8");
  if (!current.includes(`"${id}"`)) writeFileSync(yml, `${current}- id: "${id}"\n  source: market\n  official: true\n`);
}

test("Stage 1 updater sync silently installs official target from market index without taking over", async () => {
  const pluginsDir = join(scratch, "s1");
  mkdirSync(join(pluginsDir, "data", "desktop-widgets"), { recursive: true });
  writeFileSync(join(pluginsDir, "plugins.yml"), "- id: desktop-widgets\n");
  writeFileSync(join(pluginsDir, "data", "desktop-widgets", "display-id-salt"), "x".repeat(64) + "\n");

  const installedCalls = [];
  let configAnnouncements = 0;
  const specs = { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 1, requiredServices: ["fuyu.desktop-widgets/v1"] } };

  const res = await reconcileBuiltinMigrationsFromMarket({
    pluginsDir,
    specs,
    doc: { plugins: [{ name: "@fuyu/base-desktop-widgets", publisher: { official: true }, versions: [{ version: "1.0.0" }] }] },
    installOne: async (params) => {
      installedCalls.push(params.name);
      writeFakeInstalled(pluginsDir);
      return { id: params.name, version: "1.0.0" };
    },
    onConfigChanged: async () => {
      configAnnouncements += 1;
    },
    readLayoutRaw: async () => JSON.stringify({ enabled: false, widgets: [] }),
  });

  assert.deepEqual(installedCalls, ["@fuyu/base-desktop-widgets"]);
  assert.deepEqual(res.installed, ["@fuyu/base-desktop-widgets"]);
  assert.equal(configAnnouncements, 0, "Stage 1 must not trigger host takeover reload");
  const state = readMigrationState(pluginsDir);
  assert.equal(state.entries["desktop-widgets"].phase, "stage1-verified");
  assert.equal(state.entries["desktop-widgets"].activeOwner, "desktop-widgets");

  const stage1Targets = readStage1MigrationTargets(pluginsDir, specs);
  assert.deepEqual(stage1Targets.get("@fuyu/base-desktop-widgets"), {
    builtinId: "desktop-widgets",
    phase: "stage1-verified",
  });
  const decorated = attachStage1MigrationSnapshot(
    {
      plugins: [
        { name: "@fuyu/base-desktop-widgets", installedVersion: "1.0.0" },
        { name: "@fuyu/weather", installedVersion: "1.2.0" },
      ],
      installed: [
        { id: "@fuyu/base-desktop-widgets", version: "1.0.0" },
        { id: "@fuyu/weather", version: "1.2.0" },
      ],
    },
    pluginsDir,
    specs,
  );
  assert.deepEqual(decorated.plugins[0].pendingBuiltinMigration, {
    builtinId: "desktop-widgets",
    phase: "stage1-verified",
  });
  assert.equal(decorated.plugins[1].pendingBuiltinMigration, undefined);
  assert.deepEqual(decorated.installed[0].pendingBuiltinMigration, {
    builtinId: "desktop-widgets",
    phase: "stage1-verified",
  });
  assert.equal(decorated.installed[1].pendingBuiltinMigration, undefined);
});

test("Stage 2 updater sync installs missing package when online, triggers takeover, and respects user uninstall", async () => {
  const pluginsDir = join(scratch, "s2");
  mkdirSync(pluginsDir, { recursive: true });
  writeFileSync(join(pluginsDir, "plugins.yml"), "- id: desktop-widgets\n");
  const specs = { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 2, requiredServices: ["fuyu.desktop-widgets/v1"] } };

  const offlineRes = await reconcileBuiltinMigrationsFromMarket({
    pluginsDir,
    specs,
    doc: null,
    installOne: async () => {
      throw new Error("offline");
    },
  });
  assert.deepEqual(offlineRes.installed, []);
  assert.equal(readMigrationState(pluginsDir).entries["desktop-widgets"].activeOwner, "desktop-widgets");

  let reloaded = 0;
  const onlineRes = await reconcileBuiltinMigrationsFromMarket({
    pluginsDir,
    specs,
    doc: { plugins: [{ name: "@fuyu/base-desktop-widgets", publisher: { official: true }, versions: [{ version: "1.0.0" }] }] },
    installOne: async (params) => {
      writeFakeInstalled(pluginsDir, params.name, "1.0.0");
      return { id: params.name, version: "1.0.0" };
    },
    onConfigChanged: async () => {
      reloaded += 1;
    },
  });
  assert.deepEqual(onlineRes.installed, ["@fuyu/base-desktop-widgets"]);
  assert.equal(reloaded, 1);
  assert.equal(readMigrationState(pluginsDir).entries["desktop-widgets"].activeOwner, "@fuyu/base-desktop-widgets");
  assert.equal(readStage1MigrationTargets(pluginsDir, specs).size, 0, "Stage 2 takeover must no longer flag stage-1 pending migration");

  rmSync(join(pluginsDir, "packages"), { recursive: true, force: true });
  markMigrationTargetUninstalled(pluginsDir, "@fuyu/base-desktop-widgets", specs);
  let reinstallAttempts = 0;
  await reconcileBuiltinMigrationsFromMarket({
    pluginsDir,
    specs,
    doc: { plugins: [{ name: "@fuyu/base-desktop-widgets", publisher: { official: true }, versions: [{ version: "1.0.0" }] }] },
    installOne: async () => {
      reinstallAttempts += 1;
    },
  });
  assert.equal(reinstallAttempts, 0, "must not force-reinstall after user explicitly uninstalled target");
});

test("readStage1MigrationTargets covers all suppressed phases, held targets, and drops removed specs", () => {
  const pluginsDir = join(scratch, "s3");
  mkdirSync(pluginsDir, { recursive: true });
  const specs = {
    "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 2, requiredServices: ["fuyu.desktop-widgets/v1"] },
  };

  for (const phase of ["stage1-invalid", "waiting-package", "rolled-back", "untrusted-target", "config-corrupt"]) {
    writeMigrationState(pluginsDir, {
      version: 1,
      entries: {
        "desktop-widgets": {
          target: "@fuyu/base-desktop-widgets",
          stage: 2,
          phase,
          activeOwner: "desktop-widgets",
        },
      },
    });
    assert.deepEqual(readStage1MigrationTargets(pluginsDir, specs).get("@fuyu/base-desktop-widgets"), {
      builtinId: "desktop-widgets",
      phase,
    });
  }

  writeMigrationState(pluginsDir, {
    version: 1,
    entries: {
      "desktop-widgets": {
        target: "@fuyu/base-desktop-widgets",
        stage: 2,
        phase: "stage2-active",
        activeOwner: "@fuyu/base-desktop-widgets",
      },
    },
  });
  assert.equal(readStage1MigrationTargets(pluginsDir, specs).size, 0);

  holdBuiltins(pluginsDir, ["desktop-widgets"], "state write failed");
  try {
    assert.deepEqual(readStage1MigrationTargets(pluginsDir, specs).get("@fuyu/base-desktop-widgets"), {
      builtinId: "desktop-widgets",
      phase: "held",
    });
  } finally {
    releaseBuiltins(pluginsDir);
  }
  assert.equal(readStage1MigrationTargets(pluginsDir, specs).size, 0);

  writeMigrationState(pluginsDir, {
    version: 1,
    entries: {
      "desktop-widgets": {
        target: "@fuyu/base-desktop-widgets",
        stage: 1,
        phase: "stage1-verified",
        activeOwner: "desktop-widgets",
      },
    },
  });
  assert.equal(
    readStage1MigrationTargets(pluginsDir, {}).size,
    0,
    "withdrawn migration spec must not surface stale builtin-migration.json state",
  );
});
