import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createTestHost } from "../../../packages/plugin-base/src/testing/index.mjs";
import { build } from "../../../packages/plugin-cli/src/index.mjs";
import { isYearCacheFresh } from "../../../plugins/v3/official/off-work-countdown/src/holidays.ts";
import { METHODS, normalizeSettings } from "../../../plugins/v3/official/off-work-countdown/src/model.ts";
import { evaluateOffWork } from "../../../plugins/v3/official/off-work-countdown/src/schedule.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/off-work-countdown", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-offwork-sync-"));
const DAY = 86_400_000;
const HOUR = 3_600_000;
let plugin;

before(async () => {
  plugin = (await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") })).outDir;
});
after(() => rmSync(scratch, { recursive: true, force: true }));

const offline = () => {
  throw new TypeError("fetch failed");
};

function holidaysFor(request) {
  const year = Number(/(\d{4})\.json$/.exec(request.url)[1]);
  return Response.json({ year, days: [{ date: `${year}-01-01`, name: "元旦", isOffDay: true }] });
}

test("holidays that could not be fetched at startup are fetched later in the same session", async (t) => {
  const host = await createTestHost({ plugin, fetch: offline });
  t.after(() => host.stop());
  await host.clock.advance(HOUR);
  assert.equal((await host.call(METHODS.snapshot)).holidaySync.status, "error");

  host.fetch.fallback(holidaysFor);
  await host.clock.advance(DAY);
  const state = await host.call(METHODS.snapshot);
  assert.equal(state.holidaySync.status, "ready");
  assert.equal(state.holidays[`${new Date().getFullYear()}-01-01`].isOffDay, true);
});

test("a year whose holidays are not announced yet is asked for again the next day, an announced one after a month", () => {
  const now = new Date(2026, 10, 10).getTime();
  const store = (days, age) => ({ 2027: { year: 2027, days, source: "jsdelivr", fetchedAt: now - age } });
  const announced = [{ date: "2027-01-01", name: "元旦", isOffDay: true }];
  assert.equal(isYearCacheFresh(store([], HOUR), 2027, now), true);
  assert.equal(isYearCacheFresh(store([], 2 * DAY), 2027, now), false);
  assert.equal(isYearCacheFresh(store(announced, 2 * DAY), 2027, now), true);
  assert.equal(isYearCacheFresh(store(announced, 31 * DAY), 2027, now), false);
});

test("turning the plugin off while holidays are loading leaves no failed work behind", async (t) => {
  const stray = [];
  const note = (reason) => stray.push(reason);
  process.on("unhandledRejection", note);
  t.after(() => process.off("unhandledRejection", note));
  let release;
  const gate = new Promise((resolve) => {
    release = resolve;
  });
  let started;
  const loading = new Promise((resolve) => {
    started = resolve;
  });
  const fetch = () => {
    started();
    return gate.then(offline);
  };
  const host = await createTestHost({ plugin, config: { useHolidays: false }, fetch });
  t.after(() => host.stop());
  host.call(METHODS.setSettings, { useHolidays: true }).catch(() => {});
  await loading;
  const disabling = host.disable();
  await new Promise((resolve) => setTimeout(resolve, 50));
  release();
  await disabling;
  await new Promise((resolve) => setTimeout(resolve, 50));
  assert.deepEqual(stray, []);
});

test("the lunch break can be moved one field at a time to fit a later shift", () => {
  const late = normalizeSettings({ workStart: "13:00", workEnd: "22:00" });
  const started = normalizeSettings({ lunchStart: "17:00" }, late);
  assert.equal(started.lunchStart, "17:00");
  const at = new Date(2026, 10, 19, 14, 0).getTime();
  assert.equal(evaluateOffWork(at, started).phase, "to-off-work");
  const moved = normalizeSettings({ lunchEnd: "18:00" }, started);
  assert.deepEqual([moved.lunchStart, moved.lunchEnd], ["17:00", "18:00"]);
  assert.equal(evaluateOffWork(at, moved).phase, "to-lunch");
});
