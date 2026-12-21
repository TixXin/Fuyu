import assert from "node:assert/strict";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import {
  MIGRATION_STATE_FILE,
  MIGRATION_WATCHDOG_MS,
  RENAMED,
  RENAMED_SPECS,
  prepareBuiltinMigration,
  readMigrationState,
  runStage1Validation,
} from "../../../packages/plugin-base/src/host/builtin-migration.mjs";
import { createControlledClock, makeFixture as makeFixtureIn, widgetsSvc, writeMarketPackage } from "./builtinMigrationFixture.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-builtin-migration-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
const makeFixture = (name, options) => makeFixtureIn(scratch, name, options);

test("RENAMED alias table registers desktop-widgets -> @fuyu/base-desktop-widgets", () => {
  assert.equal(RENAMED["desktop-widgets"], "@fuyu/base-desktop-widgets");
  assert.equal(RENAMED_SPECS["desktop-widgets"].target, "@fuyu/base-desktop-widgets");
  assert.deepEqual(RENAMED_SPECS["desktop-widgets"].requiredServices, ["fuyu.desktop-widgets/v1"]);
  assert.equal(MIGRATION_WATCHDOG_MS, 60_000);
});

test("Stage 1 validates data and config without taking over even when market package is installed", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("stage1-coexist", { installMarket: true });

  const report = runStage1Validation({
    dir: pluginsDir,
    specs: { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 1, requiredServices: ["fuyu.desktop-widgets/v1"] } },
    layoutRaw: JSON.stringify({ enabled: true, widgets: [{ id: "todos", size: "m", x: 32, y: 32 }] }),
  });
  assert.equal(report["desktop-widgets"].phase, "stage1-verified");
  assert.equal(report["desktop-widgets"].dataVerified, true);
  assert.equal(report["desktop-widgets"].activeOwner, "desktop-widgets");

  const host = await startHost({
    dir: pluginsDir,
    builtins: builtinsDir,
    migrationSpecs: { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 1, requiredServices: ["fuyu.desktop-widgets/v1"] } },
  });
  try {
    await host.settle();
    const res = await host.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "builtin:desktop-widgets");
    const statuses = host.status();
    assert.equal(statuses.find((s) => s.id === "desktop-widgets")?.state, "running");
    assert.equal(statuses.find((s) => s.id === "@fuyu/base-desktop-widgets"), undefined);
  } finally {
    await host.stop();
  }
});

test("Stage 2 keeps builtin running when offline or market package is not yet installed", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("stage2-offline", { installMarket: false });
  const specs = { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 2, requiredServices: ["fuyu.desktop-widgets/v1"] } };

  const clock = createControlledClock();
  const host = await startHost({ dir: pluginsDir, builtins: builtinsDir, migrationSpecs: specs, migrationClock: clock });
  try {
    await host.settle();
    assert.equal(clock.pendingCount(), 0, "watchdog timer must disarm once requiredServices are registered");
    const res = await host.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "builtin:desktop-widgets");
    const saved = readMigrationState(pluginsDir);
    assert.equal(saved.entries["desktop-widgets"].phase, "waiting-package");
    assert.equal(saved.entries["desktop-widgets"].activeOwner, "desktop-widgets");
  } finally {
    await host.stop();
  }
});

test("Stage 2 takes over atomically, copies and verifies data, migrates shortcuts, and is idempotent", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("stage2-takeover", { installMarket: true });
  const specs = { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 2, requiredServices: ["fuyu.desktop-widgets/v1"] } };

  const clock = createControlledClock();
  const host = await startHost({ dir: pluginsDir, builtins: builtinsDir, migrationSpecs: specs, migrationClock: clock });
  try {
    await host.settle();
    assert.equal(clock.pendingCount(), 0, "watchdog timer must disarm once requiredServices are registered");
    const res = await host.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "market:@fuyu/base-desktop-widgets");
    assert.equal(
      readFileSync(join(pluginsDir, "data", "@fuyu", "base-desktop-widgets", "display-id-salt"), "utf8"),
      readFileSync(join(pluginsDir, "data", "desktop-widgets", "display-id-salt"), "utf8"),
    );
    assert.equal(
      readFileSync(join(pluginsDir, "data", "@fuyu", "base-desktop-widgets", "nested", "preset.json"), "utf8"),
      '{"items":[1]}\n',
    );
    const syncedConfig = JSON.parse(readFileSync(join(pluginsDir, "data", "@fuyu", "base-desktop-widgets", "config.json"), "utf8"));
    assert.equal(syncedConfig.theme, "glass");
    const kb = JSON.parse(readFileSync(join(pluginsDir, "keybindings.json"), "utf8"));
    assert.equal(kb["@fuyu/base-desktop-widgets"].toggleLock, "Ctrl+Shift+L");
    assert.equal(kb["desktop-widgets"].toggleLock, "Ctrl+Shift+L");
    const state = readMigrationState(pluginsDir);
    assert.equal(state.entries["desktop-widgets"].phase, "stage2-active");
    assert.equal(state.entries["desktop-widgets"].activeOwner, "@fuyu/base-desktop-widgets");
  } finally {
    await host.stop();
  }

  writeFileSync(join(pluginsDir, "data", "@fuyu", "base-desktop-widgets", "nested", "preset.json"), '{"items":[1,2]}\n');
  const second = prepareBuiltinMigration({ dir: pluginsDir, specs });
  assert.equal(second.entries["desktop-widgets"].activeOwner, "@fuyu/base-desktop-widgets");
  assert.equal(
    readFileSync(join(pluginsDir, "data", "@fuyu", "base-desktop-widgets", "nested", "preset.json"), "utf8"),
    '{"items":[1,2]}\n',
  );
});

test("Stage 2 60s watchdog rolls back to builtin on broken entry or 60s startup hang, and retries on version bump", async () => {
  const specs = { "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage: 2, requiredServices: ["fuyu.desktop-widgets/v1"] } };

  const broken = makeFixture("stage2-broken", {
    installMarket: true,
    marketVersion: "1.0.0",
    marketHostCode: 'export function apply() { throw new Error("corrupt market bundle"); }\n',
  });
  const host1 = await startHost({ dir: broken.pluginsDir, builtins: broken.builtinsDir, migrationSpecs: specs });
  try {
    await host1.settle();
    const res = await host1.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "builtin:desktop-widgets");
    const state = readMigrationState(broken.pluginsDir);
    assert.equal(state.entries["desktop-widgets"].phase, "rolled-back");
    assert.equal(state.entries["desktop-widgets"].activeOwner, "desktop-widgets");
    assert.match(state.entries["desktop-widgets"].rollback.reason, /corrupt market bundle|fault|failed/i);
  } finally {
    await host1.stop();
  }

  const hung = makeFixture("stage2-hung", {
    installMarket: true,
    marketVersion: "1.0.0",
    marketHostCode: "export function apply() {}\n",
  });
  const clock = createControlledClock();
  const host2 = await startHost({
    dir: hung.pluginsDir,
    builtins: hung.builtinsDir,
    migrationSpecs: specs,
    migrationClock: clock,
  });
  try {
    await host2.settle();
    assert.ok(clock.pendingCount() > 0, "60s startup watchdog must be armed while service is not ready");
    await clock.advance(MIGRATION_WATCHDOG_MS);
    await host2.settle();
    const res = await host2.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "builtin:desktop-widgets");
    const state = readMigrationState(hung.pluginsDir);
    assert.equal(state.entries["desktop-widgets"].phase, "rolled-back");
    assert.equal(state.entries["desktop-widgets"].rollback.packageVersion, "1.0.0");
    assert.match(state.entries["desktop-widgets"].rollback.reason, /timeout|fuyu\.desktop-widgets\/v1/i);
  } finally {
    await host2.stop();
  }

  const host2Restart = await startHost({ dir: hung.pluginsDir, builtins: hung.builtinsDir, migrationSpecs: specs });
  try {
    await host2Restart.settle();
    const res = await host2Restart.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "builtin:desktop-widgets");
  } finally {
    await host2Restart.stop();
  }

  writeMarketPackage(hung.pluginsDir, { version: "1.0.1" });
  const host2Upgraded = await startHost({ dir: hung.pluginsDir, builtins: hung.builtinsDir, migrationSpecs: specs });
  try {
    await host2Upgraded.settle();
    const res = await host2Upgraded.ctx.services.get(widgetsSvc).ping({});
    assert.equal(res.owner, "market:@fuyu/base-desktop-widgets");
    assert.equal(res.version, "1.0.1");
  } finally {
    await host2Upgraded.stop();
  }
});

test("Three-version transitions N -> N+1 -> N+2 -> N+1 -> N preserve old plugins.yml and data/ on every downgrade step", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("three-version-roundtrip", {
    builtinDisabled: false,
    builtinConfig: { density: "compact" },
    installMarket: true,
  });
  const specOf = (stage) => ({
    "desktop-widgets": { target: "@fuyu/base-desktop-widgets", stage, requiredServices: ["fuyu.desktop-widgets/v1"] },
  });

  const runWithStage = async (stage) => {
    const host = await startHost({ dir: pluginsDir, builtins: builtinsDir, migrationSpecs: specOf(stage) });
    try {
      await host.settle();
      return (await host.ctx.services.get(widgetsSvc).ping({})).owner;
    } finally {
      await host.stop();
    }
  };

  assert.equal(await runWithStage(1), "builtin:desktop-widgets");
  assert.equal(await runWithStage(2), "market:@fuyu/base-desktop-widgets");
  assert.equal(await runWithStage(3), "market:@fuyu/base-desktop-widgets");
  assert.equal(readMigrationState(pluginsDir).entries["desktop-widgets"].phase, "stage3-retired");
  assert.equal(existsSync(join(pluginsDir, MIGRATION_STATE_FILE)), true);

  assert.equal(await runWithStage(2), "market:@fuyu/base-desktop-widgets");
  assert.equal(await runWithStage(1), "builtin:desktop-widgets");

  const ymlAfterDowngrade = readFileSync(join(pluginsDir, "plugins.yml"), "utf8");
  assert.match(ymlAfterDowngrade, /- id: desktop-widgets/);
  assert.doesNotMatch(ymlAfterDowngrade, /- id: desktop-widgets\n  disabled: true/);
  assert.match(ymlAfterDowngrade, /density: "?compact"?/);
  assert.equal(existsSync(join(pluginsDir, "data", "desktop-widgets", "display-id-salt")), true);
  assert.equal(existsSync(join(pluginsDir, "data", "desktop-widgets", "nested", "preset.json")), true);

  const uninstalledN2 = makeFixture("stage3-uninstalled", { installMarket: false });
  prepareBuiltinMigration({ dir: uninstalledN2.pluginsDir, specs: specOf(3) });
  const n2Entry = readMigrationState(uninstalledN2.pluginsDir).entries["desktop-widgets"];
  assert.equal(n2Entry.phase, "stage3-uninstalled");
  assert.equal(n2Entry.builtinRetired, true);
  assert.equal(n2Entry.activeOwner, "@fuyu/base-desktop-widgets");
  prepareBuiltinMigration({ dir: uninstalledN2.pluginsDir, specs: specOf(2) });
  const downgradedEntry = readMigrationState(uninstalledN2.pluginsDir).entries["desktop-widgets"];
  assert.equal(downgradedEntry.builtinRetired, false);
  assert.equal(downgradedEntry.activeOwner, "desktop-widgets");
});
