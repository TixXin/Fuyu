import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { defineService } from "../../../packages/plugin-base/src/services.mjs";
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

const scratch = mkdtempSync(join(tmpdir(), "fuyu-builtin-migration-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const widgetsSvc = defineService("fuyu.desktop-widgets/v1", {
  methods: { ping: true },
  events: {},
});

function createControlledClock(initialNow = 1_766_200_000_000) {
  let current = initialNow;
  let nextId = 1;
  const timers = new Map();
  return {
    now: () => current,
    pendingCount: () => timers.size,
    PendingTimers: () => [...timers.values()].map((item) => ({ id: item.id, ms: item.ms, due: item.due })),
    setTimeout(fn, ms) {
      const id = nextId++;
      const handle = { id, unref() { return handle; } };
      timers.set(id, { id, fn, ms, due: current + ms });
      return handle;
    },
    clearTimeout(handle) {
      const id = typeof handle === "object" && handle !== null ? handle.id : handle;
      timers.delete(id);
    },
    async advance(deltaMs) {
      current += deltaMs;
      while (true) {
        const ready = [...timers.values()]
          .filter((item) => item.due <= current)
          .sort((a, b) => a.due - b.due || a.id - b.id);
        if (ready.length === 0) break;
        const first = ready[0];
        timers.delete(first.id);
        await first.fn();
      }
    },
  };
}

function makeFixture(name, {
  builtinDisabled = false,
  builtinConfig = { theme: "glass" },
  installMarket = true,
  marketVersion = "1.0.0",
  marketHostCode = null,
  legacyDataFiles = { "display-id-salt": "a".repeat(64) + "\n", "nested/preset.json": '{"items":[1]}\n' },
  keybindings = { "desktop-widgets": { toggleLock: "Ctrl+Shift+L" } },
} = {}) {
  const root = join(scratch, name);
  const builtinsDir = join(root, "builtins");
  const pluginsDir = join(root, "plugins-v3");
  mkdirSync(join(builtinsDir, "desktop-widgets", "host"), { recursive: true });
  mkdirSync(pluginsDir, { recursive: true });

  writeFileSync(
    join(builtinsDir, "builtins.json"),
    JSON.stringify({
      format: 1,
      plugins: [
        {
          id: "desktop-widgets",
          kind: "builtin",
          layer: "foundation",
          root: "desktop-widgets",
          host: "host/index.mjs",
          provides: ["fuyu.desktop-widgets/v1"],
        },
      ],
    }),
  );

  writeFileSync(
    join(builtinsDir, "desktop-widgets", "host", "index.mjs"),
    `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.desktop-widgets/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { ping: async () => ({ owner: "builtin:desktop-widgets" }) });
}
`,
  );

  const configLines = Object.entries(builtinConfig).map(([k, v]) => `    ${k}: ${JSON.stringify(v)}`);
  const ymlLines = [
    "- id: desktop-widgets",
    ...(builtinDisabled ? ["  disabled: true"] : []),
    ...(configLines.length > 0 ? ["  config:", ...configLines] : []),
  ];
  writeFileSync(join(pluginsDir, "plugins.yml"), `${ymlLines.join("\n")}\n`);

  if (legacyDataFiles) {
    for (const [rel, content] of Object.entries(legacyDataFiles)) {
      const target = join(pluginsDir, "data", "desktop-widgets", ...rel.split("/"));
      mkdirSync(join(target, ".."), { recursive: true });
      writeFileSync(target, content);
    }
  }

  if (keybindings) {
    writeFileSync(join(pluginsDir, "keybindings.json"), `${JSON.stringify(keybindings, null, 2)}\n`);
  }

  if (installMarket) {
    writeMarketPackage(pluginsDir, { version: marketVersion, hostCode: marketHostCode });
  }

  return { root, builtinsDir, pluginsDir };
}

function writeMarketPackage(pluginsDir, { version = "1.0.0", hostCode = null } = {}) {
  const pkgDir = join(pluginsDir, "packages", "@fuyu", "base-desktop-widgets");
  mkdirSync(join(pkgDir, "dist"), { recursive: true });
  mkdirSync(join(pkgDir, "assets"), { recursive: true });
  writeFileSync(join(pkgDir, "assets", "icon.svg"), '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><rect width="20" height="20" x="2" y="2" rx="4"/></svg>\n');
  writeFileSync(
    join(pkgDir, "package.json"),
    JSON.stringify({
      name: "@fuyu/base-desktop-widgets",
      version,
      type: "module",
      license: "MIT",
      repository: "https://github.com/TixXin/fuyu",
      engines: { fuyu: ">=0.3.19-beta.6" },
      fuyu: {
        manifest: 1,
        displayName: { "zh-CN": "桌面组件基座", en: "Desktop Widgets Base" },
        description: { "zh-CN": "管理桌面组件画布。", en: "Manage desktop widgets canvas." },
        icon: "assets/icon.svg",
        categories: ["utilities"],
        platforms: ["windows", "macos"],
        host: "dist/host.js",
        provides: ["fuyu.desktop-widgets/v1"],
      },
    }),
  );
  const code =
    hostCode ??
    `import { defineService } from "@fuyu/plugin-base/services";
const svc = defineService("fuyu.desktop-widgets/v1", { methods: { ping: true }, events: {} });
export function apply(ctx) {
  ctx.services.provide(svc, { ping: async () => ({ owner: "market:@fuyu/base-desktop-widgets", version: ${JSON.stringify(version)} }) });
}
`;
  writeFileSync(join(pkgDir, "dist", "host.js"), code);
}

test("RENAMED alias table registers desktop-widgets -> @fuyu/base-desktop-widgets", () => {
  assert.equal(RENAMED["desktop-widgets"], "@fuyu/base-desktop-widgets");
  assert.equal(RENAMED_SPECS["desktop-widgets"].target, "@fuyu/base-desktop-widgets");
  assert.deepEqual(RENAMED_SPECS["desktop-widgets"].requiredServices, ["fuyu.desktop-widgets/v1"]);
  assert.equal(MIGRATION_WATCHDOG_MS, 60_000);
});

test("Stage 1 validates data and config without taking over even when market package is installed", async () => {
  const { builtinsDir, pluginsDir } = makeFixture("stage1-coexist", { installMarket: true });
  const existingYml = readFileSync(join(pluginsDir, "plugins.yml"), "utf8");
  writeFileSync(
    join(pluginsDir, "plugins.yml"),
    `${existingYml}- id: "@fuyu/base-desktop-widgets"\n  source: market\n  official: true\n`,
  );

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
