import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestHost } from "@fuyu/plugin-base/testing";
import { build } from "@fuyu/plugin-cli";
import { timersV1, todosV1 } from "@fuyu/plugin-services";
import { METHODS as ALARM } from "../../../plugins/v3/official/alarm/src/model.ts";
import { METHODS as CALC } from "../../../plugins/v3/official/calculator/src/model.ts";
import { METHODS as COUNTDOWN } from "../../../plugins/v3/official/countdown/src/model.ts";
import { METHODS as EXT_STORAGE } from "../../../plugins/v3/official/external-storage/src/types.ts";
import { METHODS as FILE_SEARCH } from "../../../plugins/v3/official/file-search/src/model.ts";
import { METHODS as HEALTH } from "../../../plugins/v3/official/health-reminders/src/model.ts";
import { METHODS as IMAGE_HOST } from "../../../plugins/v3/official/image-host/src/model.ts";
import { METHODS as LAUNCHER } from "../../../plugins/v3/official/launcher/src/model.ts";
import { METHODS as OFF_WORK } from "../../../plugins/v3/official/off-work-countdown/src/model.ts";
import { METHODS as POMODORO } from "../../../plugins/v3/official/pomodoro/src/model.ts";
import { METHODS as STOCK } from "../../../plugins/v3/official/stock/src/model.ts";
import { METHODS as TELEPROMPTER } from "../../../plugins/v3/official/teleprompter/src/model.ts";
import { METHODS as TODO_DIGEST } from "../../../plugins/v3/official/todo-digest/src/model.ts";
import { METHODS as TODO_RING } from "../../../plugins/v3/official/todo-ring/src/model.ts";
import { METHODS as WORLD_CLOCK } from "../../../plugins/v3/official/world-clock/src/model.ts";

const OFFICIAL_DIR = fileURLToPath(new URL("../../../plugins/v3/official/", import.meta.url));
const BUILD_CONCURRENCY = 4;
const scratch = mkdtempSync(join(tmpdir(), "fuyu-official-datadir-"));
const builtDirs = new Map();
let prevExt;
let prevLauncher;
let prevLauncherDirs;

const CASES = [
  {
    slug: "alarm",
    file: "alarms.json",
    get: ALARM.snapshot,
    set: ALARM.setSettings,
    patch: { snoozeMinutes: 10 },
    pick: (s) => s.settings.snoozeMinutes,
    expected: 10,
  },
  {
    slug: "calculator",
    settles: true,
    file: "prefs.json",
    get: CALC.prefs,
    set: CALC.setSettings,
    patch: { digits: 6 },
    pick: (s) => s.settings.digits,
    expected: 6,
  },
  {
    slug: "countdown",
    file: "countdown.json",
    get: COUNTDOWN.snapshot,
    set: COUNTDOWN.setSettings,
    patch: { showInBar: false },
    pick: (s) => s.settings.showInBar,
    expected: false,
  },
  {
    slug: "external-storage",
    file: "config.json",
    get: EXT_STORAGE.getState,
    set: EXT_STORAGE.setConfig,
    patch: { showHidden: true },
    pick: (s) => s.config.showHidden,
    expected: true,
  },
  {
    slug: "file-search",
    file: "config.json",
    get: FILE_SEARCH.getState,
    set: FILE_SEARCH.setSettings,
    patch: { rememberQuery: false },
    pick: (s) => s.settings.rememberQuery,
    expected: false,
  },
  {
    slug: "health-reminders",
    file: "config.json",
    get: HEALTH.snapshot,
    set: HEALTH.setSettings,
    patch: { barMetric: "water" },
    pick: (s) => s.settings.barMetric,
    expected: "water",
  },
  {
    slug: "image-host",
    file: "config.json",
    get: IMAGE_HOST.state,
    set: IMAGE_HOST.setConfig,
    patch: { copyAs: "markdown" },
    pick: (s) => s.config.copyAs,
    expected: "markdown",
  },
  {
    slug: "launcher",
    file: "launcher.json",
    get: LAUNCHER.getState,
    set: LAUNCHER.setSettings,
    patch: { recordRecent: false },
    pick: (s) => s.settings.recordRecent,
    expected: false,
  },
  {
    slug: "off-work-countdown",
    settles: true,
    file: "config.json",
    get: OFF_WORK.snapshot,
    set: OFF_WORK.setSettings,
    patch: { workEnd: "17:30", useHolidays: false },
    pick: (s) => s.settings.workEnd,
    expected: "17:30",
  },
  {
    slug: "pomodoro",
    file: "pomodoro.json",
    get: POMODORO.snapshot,
    set: POMODORO.setSettings,
    patch: { focusMinutes: 30 },
    pick: (s) => s.settings.focusMinutes,
    expected: 30,
  },
  {
    slug: "stock",
    file: "config.json",
    get: STOCK.getState,
    set: STOCK.setSettings,
    patch: { refreshSeconds: 60 },
    pick: (s) => s.settings.refreshSeconds,
    expected: 60,
  },
  {
    slug: "teleprompter",
    file: "config.json",
    get: TELEPROMPTER.snapshot,
    set: TELEPROMPTER.setSettings,
    patch: { mirror: true },
    pick: (s) => s.settings.mirror,
    expected: true,
  },
  {
    slug: "todo-digest",
    file: "todo-digest.json",
    get: TODO_DIGEST.state,
    set: TODO_DIGEST.setSettings,
    patch: { autoWrite: true },
    pick: (s) => s.settings.autoWrite,
    expected: true,
  },
  {
    slug: "todo-ring",
    file: "todo-ring.json",
    get: TODO_RING.snapshot,
    set: TODO_RING.setSettings,
    patch: { clickToComplete: true },
    pick: (s) => s.settings.clickToComplete,
    expected: true,
  },
  {
    slug: "world-clock",
    file: "world-clock.json",
    get: WORLD_CLOCK.snapshot,
    set: WORLD_CLOCK.setSettings,
    patch: { showSeconds: true },
    pick: (s) => s.settings.showSeconds,
    expected: true,
  },
];

const FAKE_SERVICES = [
  [
    timersV1,
    {
      list: () => ({ timers: [], at: Date.now() }),
      start: ({ kind, durationMs, hidden }) => ({
        timer: { id: "t-1", kind, durationMs, elapsedMs: 0, runningSince: Date.now(), alerted: false, hidden },
      }),
      pause: () => ({ timer: null }),
      resume: () => ({ timer: null }),
      extend: () => ({ timer: null }),
      remove: () => ({ removed: false }),
      dismissRinging: () => ({ removed: 0 }),
      adopt: () => ({ timers: [], added: 0, at: Date.now() }),
    },
  ],
  [
    todosV1,
    {
      list: () => ({ date: "2026-12-13", todos: [], scheduled: [], activeTodoId: null, note: "" }),
      days: () => ({ days: [] }),
      add: () => ({ todo: null }),
      update: () => ({ todo: null }),
      remove: () => ({ removed: false }),
      note: () => ({ date: "2026-12-13", note: "" }),
      setNote: () => ({ date: "2026-12-13", note: "" }),
    },
  ],
];

async function change(host, item) {
  const saving = host.call(item.set, item.patch, { window: "settings" });
  saving.catch(() => {});
  if (item.settles) {
    await host.idle();
    await host.clock.advance(500);
  }
  return saving;
}

async function openPluginHost(outDir) {
  const host = await createTestHost({
    plugin: outDir,
    services: FAKE_SERVICES,
    fetch: () => new Response("{}", { status: 200, headers: { "content-type": "application/json" } }),
  });
  if (!host.ctx["screenshot.actions"]) {
    host.ctx.provide("screenshot.actions", true);
    host.ctx["screenshot.actions"] = { register: () => () => {} };
    host.ctx.reflect.accessor("screenshotActions", {
      get() {
        return this["screenshot.actions"];
      },
    });
    await host.idle();
  }
  return host;
}

before(async () => {
  prevExt = process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN;
  prevLauncher = process.env.FUYU_LAUNCHER_DRY_RUN;
  prevLauncherDirs = process.env.FUYU_LAUNCHER_APP_DIRS;
  const emptyApps = join(scratch, "empty-apps");
  mkdirSync(emptyApps, { recursive: true });
  process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN = "1";
  process.env.FUYU_LAUNCHER_DRY_RUN = "1";
  process.env.FUYU_LAUNCHER_APP_DIRS = emptyApps;

  const queue = [...CASES];
  const worker = async () => {
    while (queue.length > 0) {
      const item = queue.shift();
      const built = await build(join(OFFICIAL_DIR, item.slug), {
        official: true,
        allowExperimental: false,
        outDir: join(scratch, "built", item.slug),
      });
      builtDirs.set(item.slug, built.outDir);
    }
  };
  await Promise.all(Array.from({ length: Math.min(BUILD_CONCURRENCY, CASES.length) }, worker));
});

after(() => {
  if (prevExt === undefined) delete process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN;
  else process.env.FUYU_EXTERNAL_STORAGE_DRY_RUN = prevExt;
  if (prevLauncher === undefined) delete process.env.FUYU_LAUNCHER_DRY_RUN;
  else process.env.FUYU_LAUNCHER_DRY_RUN = prevLauncher;
  if (prevLauncherDirs === undefined) delete process.env.FUYU_LAUNCHER_APP_DIRS;
  else process.env.FUYU_LAUNCHER_APP_DIRS = prevLauncherDirs;
  rmSync(scratch, { recursive: true, force: true });
});

for (const item of CASES) {
  test(`${item.slug}: creates missing ctx.dataDir and surfaces write failures`, async () => {
    const outDir = builtDirs.get(item.slug);

    const freshHost = await openPluginHost(outDir);
    try {
      assert.equal(existsSync(freshHost.dataDir), false, `${item.slug}: dataDir must not pre-exist`);
      const saved = await change(freshHost, item);
      assert.equal(item.pick(saved), item.expected, `${item.slug}: saved response value`);
      assert.equal(existsSync(join(freshHost.dataDir, item.file)), true, `${item.slug}: ${item.file} created`);
      assert.deepEqual(
        readdirSync(freshHost.dataDir).filter((name) => name.endsWith(".tmp")),
        [],
        `${item.slug}: no .tmp leftover`,
      );
    } finally {
      await freshHost.stop();
    }

    const failHost = await openPluginHost(outDir);
    try {
      const beforeValue = item.pick(await failHost.call(item.get, undefined, { window: "settings" }));
      assert.notEqual(beforeValue, item.expected, `${item.slug}: patch must differ from default`);
      mkdirSync(join(failHost.dir, "data", "@fuyu"), { recursive: true });
      writeFileSync(failHost.dataDir, "blocker", "utf8");
      await assert.rejects(
        change(failHost, item),
        `${item.slug}: setSettings must reject when ctx.dataDir write fails`,
      );
      const afterFail = item.pick(await failHost.call(item.get, undefined, { window: "settings" }));
      assert.equal(afterFail, beforeValue, `${item.slug}: failed write must not mutate in-memory settings`);
    } finally {
      await failHost.stop();
    }
  });
}
