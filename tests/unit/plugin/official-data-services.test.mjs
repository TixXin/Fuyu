import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { build, check } from "@fuyu/plugin-cli";
import { createTestHost } from "@fuyu/plugin-base/testing";
import {
  fuyuCountdownV1,
  fuyuPomodoroV1,
  fuyuStockV1,
  fuyuWorldClockV1,
  messagesV1,
  timersV1,
  todosV1,
} from "@fuyu/plugin-services";

const OFFICIAL_DIR = fileURLToPath(new URL("../../../plugins/v3/official/", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-official-data-services-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

test("all 4 official plugins pass strict official market checks with their read-only service declarations", async () => {
  const cases = [
    ["pomodoro", "fuyu.pomodoro/v1"],
    ["countdown", "fuyu.countdown/v1"],
    ["world-clock", "fuyu.world-clock/v1"],
    ["stock", "fuyu.stock/v1"],
  ];
  for (const [folder, service] of cases) {
    const dir = join(OFFICIAL_DIR, folder);
    const result = await check(dir, { official: true, market: true, allowExperimental: false });
    assert.deepEqual(result.errors, [], `${folder} check errors: ${JSON.stringify(result.errors)}`);
    assert.deepEqual(result.warnings, [], `${folder} check warnings: ${JSON.stringify(result.warnings)}`);
    const built = await build(dir, { official: true, allowExperimental: false, outDir: join(scratch, `check-${folder}`) });
    assert.equal(built.manifest.version, JSON.parse(readFileSync(join(dir, "package.json"), "utf8")).version);
    assert.ok(built.manifest.fuyu.provides.includes(service), `${folder} should provide ${service}`);
  }
});

test("fuyu.countdown/v1 exposes configured countdowns, primary item, and live changed events", async (t) => {
  const built = await build(join(OFFICIAL_DIR, "countdown"), {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-countdown"),
  });
  const host = await createTestHost({
    plugin: built.outDir,
    data: {
      "countdown.json": {
        order: "date",
        pageRows: 5,
        showDate: false,
        pastMode: "elapsed",
        remindOnDay: true,
        remindAhead: false,
        aheadDays: 1,
        showInBar: true,
        barTarget: "pinned",
        barStyle: "days",
        reminded: { day: "", ids: [] },
        items: [
          {
            id: "launch",
            title: "Fuyu 1.0",
            date: "2027-06-01",
            pinned: true,
            kind: "countdown",
            repeat: false,
            bgRev: null,
            backgroundDataUrl: null,
          },
        ],
      },
    },
  });
  t.after(() => host.stop());
  host.expectStatus("running");

  const service = host.ctx.services.get(fuyuCountdownV1);
  const changes = [];
  const off = service.on("changed", (payload) => changes.push(payload));
  t.after(off);

  const list = await service.list();
  assert.equal(list.items.length, 1);
  assert.equal(list.items[0].title, "Fuyu 1.0");
  assert.equal(list.primaryId, "launch");
  assert.equal(list.sample, false);

  const primary = await service.primary();
  assert.equal(primary.item?.id, "launch");
  assert.equal(primary.total, 1);

  await host.call("countdown:add", { title: "Birthday", date: "2027-08-15", kind: "countdown", repeat: true });
  assert.equal(changes.length, 1);
  assert.equal(changes[0].items.length, 2);
});

test("fuyu.world-clock/v1 exposes configured cities, focused city, and live changed events", async (t) => {
  const built = await build(join(OFFICIAL_DIR, "world-clock"), {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-world-clock"),
  });
  const host = await createTestHost({ plugin: built.outDir });
  t.after(() => host.stop());
  host.expectStatus("running");

  const service = host.ctx.services.get(fuyuWorldClockV1);
  const changes = [];
  const off = service.on("changed", (payload) => changes.push(payload));
  t.after(off);

  const initial = await service.cities();
  assert.ok(initial.cities.length >= 1);
  assert.ok(initial.focusedId);

  const focused = await service.focused();
  assert.equal(focused.city?.id, initial.focusedId);
  assert.equal(focused.total, initial.cities.length);

  await host.call("world-clock:add", { timeZone: "Europe/Berlin", labelZh: "柏林", labelEn: "Berlin", shortCode: "BER" });
  assert.equal(changes.length, 1);
  assert.ok(changes[0].cities.some((city) => city.timeZone === "Europe/Berlin"));
});

test("fuyu.pomodoro/v1 exposes live status, today summary, and changed events", async (t) => {
  const built = await build(join(OFFICIAL_DIR, "pomodoro"), {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-pomodoro"),
  });
  let seq = 0;
  const timers = new Map();
  const host = await createTestHost({
    plugin: built.outDir,
    services: [
      [
        timersV1,
        {
          list: () => ({ timers: [...timers.values()], at: Date.now() }),
          start: ({ kind, durationMs, hidden }) => {
            const id = `t-${++seq}`;
            const timer = { id, kind, durationMs, elapsedMs: 0, runningSince: Date.now(), alerted: false, owner: "@fuyu/pomodoro", hidden };
            timers.set(id, timer);
            return { timer };
          },
          pause: ({ id }) => {
            const timer = timers.get(id);
            timer.elapsedMs += Math.max(0, Date.now() - (timer.runningSince ?? Date.now()));
            timer.runningSince = null;
            return { timer };
          },
          resume: ({ id }) => {
            const timer = timers.get(id);
            timer.runningSince = Date.now();
            return { timer };
          },
          extend: ({ id, byMs = 60_000 }) => {
            const timer = timers.get(id);
            timer.durationMs += byMs;
            return { timer };
          },
          remove: ({ id }) => ({ removed: timers.delete(id) }),
          dismissRinging: () => ({ removed: 0 }),
          adopt: () => ({ timers: [...timers.values()], added: 0, at: Date.now() }),
        },
      ],
      [
        todosV1,
        {
          list: () => ({ date: "2026-12-09", todos: [], note: "" }),
          days: () => ({ days: [] }),
          add: () => ({ todo: null }),
          update: () => ({ todo: null }),
          remove: () => ({ removed: false }),
          note: () => ({ date: "2026-12-09", note: "" }),
          setNote: () => ({ date: "2026-12-09", note: "" }),
        },
      ],
      [
        messagesV1,
        {
          sources: () => ({ sources: [] }),
          notify: () => ({ shown: true, receivedAt: Date.now() }),
          clear: () => ({ cleared: 0 }),
        },
      ],
    ],
  });
  t.after(() => host.stop());
  host.expectStatus("running");

  const service = host.ctx.services.get(fuyuPomodoroV1);
  const changes = [];
  const off = service.on("changed", (payload) => changes.push(payload));
  t.after(off);

  const idle = await service.status();
  assert.equal(idle.active, false);
  assert.equal(idle.state, "idle");
  assert.equal(idle.phase, null);

  const today = await service.today();
  assert.equal(today.rounds, 0);
  assert.equal(today.focusMinutes, 25);

  await host.call("start", {});
  const active = await service.status();
  assert.equal(active.active, true);
  assert.equal(active.state, "running");
  assert.equal(active.phase, "focus");
  assert.ok(typeof active.remainingMs === "number" && active.remainingMs > 0);
  assert.ok(changes.some((event) => event.active === true && event.phase === "focus"));

  await host.call("stop", {});
});

test("fuyu.stock/v1 exposes watchlist, merged quotes, and live changed events", async (t) => {
  const built = await build(join(OFFICIAL_DIR, "stock"), {
    official: true,
    allowExperimental: false,
    outDir: join(scratch, "built-stock"),
  });
  const host = await createTestHost({
    plugin: built.outDir,
    data: {
      "config.json": {
        stocks: [{ id: "105.AAPL", code: "AAPL", name: "Apple", kind: "US" }],
        sample: false,
        layout: "split",
        refreshSeconds: 60,
        colorScheme: "greenUp",
        showInBar: true,
        barMode: "rotate",
        barSeconds: 5,
        barPrice: false,
        refreshOnOpen: false,
      },
      "cache.json": {
        quotes: [{ id: "105.AAPL", price: 245.5, change: 3.2, percent: 1.32, time: 1_760_000_000_000 }],
      },
    },
  });
  t.after(() => host.stop());
  host.expectStatus("running");

  const service = host.ctx.services.get(fuyuStockV1);
  const changes = [];
  const off = service.on("changed", (payload) => changes.push(payload));
  t.after(off);

  const list = await service.watchlist();
  assert.equal(list.stocks.length, 1);
  assert.equal(list.stocks[0].code, "AAPL");
  assert.equal(list.colorScheme, "greenUp");

  const quotes = await service.quotes();
  assert.equal(quotes.ready, true);
  assert.equal(quotes.stocks.length, 1);
  assert.equal(quotes.stocks[0].quote?.price, 245.5);

  await host.call("setSettings", { colorScheme: "redUp" });
  assert.ok(changes.length >= 1);
  assert.equal(changes.at(-1).colorScheme, "redUp");
});
