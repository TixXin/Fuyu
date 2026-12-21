import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import {
  BuiltinMigrationWatchdog,
  MIGRATION_STATE_FILE,
  filterMigrationPlan,
  prepareBuiltinMigration,
  readMigrationState,
  runStage1Validation,
  writeMigrationState,
} from "../../../packages/plugin-base/src/host/builtin-migration.mjs";
import { TARGET, makeFixture as makeFixtureIn, specOf, widgetsSvc, writeMarketPackage } from "./builtinMigrationFixture.mjs";

const scratch = mkdtempSync(join(tmpdir(), "fuyu-builtin-migration-trust-"));
after(() => rmSync(scratch, { recursive: true, force: true }));
const makeFixture = (name, options) => makeFixtureIn(scratch, name, options);
const ymlOf = (dir) => readFileSync(join(dir, "plugins.yml"), "utf8");
const blockOf = (yml, id) => yml.split(/^(?=- )/m).find((block) => block.split("\n")[0].includes(id)) ?? "";
const disabledIn = (yml, id) => /\n {2}disabled: true/.test(blockOf(yml, id)) || /^- disabled: true/.test(blockOf(yml, id));
const targetData = (dir) => join(dir, "data", "@fuyu", "base-desktop-widgets");

async function ownerOf(pluginsDir, builtinsDir, specs) {
  const host = await startHost({ dir: pluginsDir, builtins: builtinsDir, migrationSpecs: specs });
  try {
    await host.settle();
    return (await host.ctx.services.get(widgetsSvc).ping({})).owner;
  } finally {
    await host.stop();
  }
}

test("an installed target with no plugins.yml entry is untrusted: nothing is copied and no official entry is written", () => {
  const { pluginsDir } = makeFixture("no-entry", { targetEntry: null });
  const before = ymlOf(pluginsDir);
  const rec = prepareBuiltinMigration({ dir: pluginsDir, specs: specOf(2) }).entries["desktop-widgets"];
  assert.equal(rec.activeOwner, "desktop-widgets");
  assert.equal(rec.phase, "untrusted-target");
  assert.match(rec.validationError, /plugins\.yml/);
  assert.equal(ymlOf(pluginsDir), before);
  assert.equal(existsSync(targetData(pluginsDir)), false);
});

test("an unreviewed or unverified target entry stays untrusted and the builtin keeps running", async () => {
  for (const [name, entry] of [
    ["unreviewed", `- id: "${TARGET}"\n  source: market\n  official: true\n  unreviewed: true\n`],
    ["manual", `- id: "${TARGET}"\n  source: manual\n  official: true\n`],
  ]) {
    const { builtinsDir, pluginsDir } = makeFixture(`untrusted-${name}`, { targetEntry: entry });
    assert.equal(await ownerOf(pluginsDir, builtinsDir, specOf(2)), "builtin:desktop-widgets");
    assert.equal(readMigrationState(pluginsDir).entries["desktop-widgets"].phase, "untrusted-target");
    assert.equal(existsSync(targetData(pluginsDir)), false);
  }
});

test("a tampered state naming an untrusted target as owner keeps the builtin and holds the target back", () => {
  const { pluginsDir } = makeFixture("tampered", { targetEntry: `- id: "${TARGET}"\n  source: market\n  official: true\n  unreviewed: true\n` });
  writeMigrationState(pluginsDir, { entries: { "desktop-widgets": { target: TARGET, stage: 2, phase: "stage2-active", activeOwner: TARGET } } });
  const plan = filterMigrationPlan({
    entries: [{ id: "desktop-widgets" }, { id: TARGET, source: "market", official: true, unreviewed: true }],
    builtins: [{ id: "desktop-widgets" }],
    dir: pluginsDir,
    specs: specOf(2),
  });
  assert.deepEqual(plan.builtins.map((item) => item.id), ["desktop-widgets"]);
  assert.deepEqual(plan.entries.map((item) => item.id), ["desktop-widgets"]);
});

test("an unreadable migration state fails closed for one start and is recomputed on the next", () => {
  const { pluginsDir } = makeFixture("corrupt-state");
  writeFileSync(join(pluginsDir, MIGRATION_STATE_FILE), "{not json");
  const first = prepareBuiltinMigration({ dir: pluginsDir, specs: specOf(2) }).entries["desktop-widgets"];
  assert.equal(first.activeOwner, "desktop-widgets");
  assert.equal(first.phase, "state-corrupt");
  assert.equal(existsSync(targetData(pluginsDir)), false);
  const second = prepareBuiltinMigration({ dir: pluginsDir, specs: specOf(2) }).entries["desktop-widgets"];
  assert.equal(second.activeOwner, TARGET);
});

test("a migration that cannot write its state does not take the host down and leaves the builtin in charge", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("unwritable-state");
  mkdirSync(join(pluginsDir, MIGRATION_STATE_FILE));
  assert.equal(await ownerOf(pluginsDir, builtinsDir, specOf(2)), "builtin:desktop-widgets");
  assert.equal(existsSync(targetData(pluginsDir)), false);
});

test("the on/off switch moves with the owner: takeover copies the builtin switch, rollback copies the target switch back", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("switch-move", { builtinDisabled: true });
  prepareBuiltinMigration({ dir: pluginsDir, specs: specOf(2) });
  assert.equal(disabledIn(ymlOf(pluginsDir), TARGET), true);
  assert.equal(disabledIn(ymlOf(pluginsDir), "desktop-widgets"), true);

  const enabledTarget = ymlOf(pluginsDir).replace(blockOf(ymlOf(pluginsDir), TARGET), `- id: "${TARGET}"\n  source: market\n  official: true\n`);
  writeFileSync(join(pluginsDir, "plugins.yml"), enabledTarget);
  writeMarketPackage(pluginsDir, { hostCode: 'export function apply() { throw new Error("broken build"); }\n' });

  assert.equal(await ownerOf(pluginsDir, builtinsDir, specOf(2)), "builtin:desktop-widgets");
  assert.equal(readMigrationState(pluginsDir).entries["desktop-widgets"].phase, "rolled-back");
  assert.equal(disabledIn(ymlOf(pluginsDir), "desktop-widgets"), false);
});

test("the watchdog attaches no listeners when no entry is at stage 2", () => {
  const { pluginsDir } = makeFixture("watchdog-stage1");
  let hooked = 0;
  const hook = () => {
    hooked += 1;
    return () => {};
  };
  const watchdog = new BuiltinMigrationWatchdog({
    dir: pluginsDir,
    specs: specOf(1),
    services: { watch: hook, list: () => [] },
    getEntry: () => null,
    reapply: async () => {},
  });
  watchdog.install({ on: hook })();
  assert.equal(hooked, 0);
});

test("stage 1 re-validation with unchanged data does not rewrite the state, and a changed data folder is checked again", () => {
  const { pluginsDir } = makeFixture("stage1-unchanged");
  let clock = 1_000;
  const now = () => (clock += 1);
  runStage1Validation({ dir: pluginsDir, specs: specOf(1), now });
  const first = readFileSync(join(pluginsDir, MIGRATION_STATE_FILE), "utf8");
  runStage1Validation({ dir: pluginsDir, specs: specOf(1), now });
  assert.equal(readFileSync(join(pluginsDir, MIGRATION_STATE_FILE), "utf8"), first);

  writeFileSync(join(pluginsDir, "data", "desktop-widgets", "config.json"), "[1]\n");
  const changed = runStage1Validation({ dir: pluginsDir, specs: specOf(1), now })["desktop-widgets"];
  assert.equal(changed.phase, "stage1-invalid");
  assert.equal(changed.dataVerified, false);
});

test("a development build of the target held back by the builtin is reported with the reason", () => {
  const { pluginsDir } = makeFixture("dev-held", { installMarket: false });
  const plan = filterMigrationPlan({
    entries: [{ id: "desktop-widgets" }, { id: TARGET, source: "dev", path: "../dev" }],
    builtins: [{ id: "desktop-widgets" }],
    dir: pluginsDir,
    specs: specOf(1),
  });
  assert.deepEqual(plan.entries.map((item) => item.id), ["desktop-widgets"]);
  assert.deepEqual(plan.held.map((item) => item.id), [TARGET]);
  assert.match(plan.held[0].reason, /desktop-widgets/);
});
