import assert from "node:assert/strict";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { apply as applyCountdown } from "../../../plugins/v3/official/countdown/src/host.ts";
import { apply as applyHealth } from "../../../plugins/v3/official/health-reminders/src/host.ts";
import { runOfficialHost } from "./officialHostHarness.mjs";

const MINUTE = 60_000;
const NOON = new Date(2026, 10, 19, 12, 0, 0).getTime();

function start(t, apply, { files = {}, ...options }) {
  const dataDir = mkdtempSync(join(tmpdir(), "fuyu-official-notices-"));
  t.after(() => rmSync(dataDir, { recursive: true, force: true }));
  for (const [name, content] of Object.entries(files)) writeFileSync(join(dataDir, name), JSON.stringify(content));
  const notices = [];
  const host = runOfficialHost(t, apply, {
    now: NOON,
    ...options,
    dataDir,
    services: {
      "messages/v1": {
        notify: async (notice) => {
          notices.push(notice);
          return { shown: true, receivedAt: 0 };
        },
      },
    },
  });
  return { ...host, notices };
}

const only = (kind) => ({
  sedentary: { enabled: kind === "sedentary", intervalMinutes: 45, idleResetMinutes: 5, snoozeMinutes: 10 },
  water: { enabled: kind === "water", intervalMinutes: 45, snoozeMinutes: 10 },
  eyeCare: { enabled: kind === "eyeCare", intervalMinutes: 20, snoozeMinutes: 5 },
});

for (const locale of ["zh-CN", "en"]) {
  for (const kind of ["sedentary", "water", "eyeCare"]) {
    test(`${locale}: the snooze button on a ${kind} notice snoozes that reminder`, async (t) => {
      const host = start(t, applyHealth, { locale, files: { "config.json": only(kind) } });
      for (let i = 0; i < 46 && host.notices.length === 0; i += 1) await host.advance(MINUTE);
      const [notice] = host.notices;
      assert.ok(notice, "the reminder came up");
      host.emit("messages/v1", "action", { pluginId: "@fuyu/health-reminders", source: "@fuyu/health-reminders", action: notice.actions[1] });
      const { state } = await host.call("snapshot");
      assert.ok(state[kind].snoozedUntil > NOON, `${kind} is snoozed after pressing ${notice.actions[1]}`);
      for (const other of ["sedentary", "water", "eyeCare"]) if (other !== kind) assert.equal(state[other].snoozedUntil, null);
    });
  }
}

const saved = (stoppedAt) => ({
  date: "2026-11-19",
  sedentary: { elapsedMs: 40 * MINUTE, dueAt: null, snoozedUntil: null, notifiedAt: null },
  water: { elapsedMs: 10 * MINUTE, dueAt: null, snoozedUntil: null, notifiedAt: null, cupsToday: 3 },
  eyeCare: { elapsedMs: 15 * MINUTE, dueAt: null, snoozedUntil: null, notifiedAt: null, restingUntil: null },
  standsToday: 2,
  eyeRestsToday: 4,
  manualPaused: false,
  lastTickAt: stoppedAt,
});

test("hours with the PC off do not count as sitting, and today's counts stay", async (t) => {
  const host = start(t, applyHealth, { files: { "config.json": only("sedentary"), "state.json": saved(NOON - 120 * MINUTE) } });
  const { state } = await host.call("snapshot");
  assert.equal(state.sedentary.elapsedMs, 0);
  assert.equal(state.eyeCare.elapsedMs, 0);
  assert.deepEqual([state.water.cupsToday, state.standsToday, state.eyeRestsToday], [3, 2, 4]);
});

test("a quick restart keeps the time already sat", async (t) => {
  const host = start(t, applyHealth, { files: { "config.json": only("sedentary"), "state.json": saved(NOON - MINUTE) } });
  const { state } = await host.call("snapshot");
  assert.equal(state.sedentary.elapsedMs, 40 * MINUTE);
});

const birthday = { id: "b", title: "Birthday", date: "2020-11-22", pinned: true, kind: "countdown", repeat: true };

test("an advance reminder for a yearly date names this year's date", async (t) => {
  const host = start(t, applyCountdown, { files: { "countdown.json": { items: [birthday], remindAhead: true, aheadDays: 3 } } });
  await host.advance(6_000);
  assert.equal(host.notices.length, 1);
  assert.match(host.notices[0].body, /2026-11-22/);
});

test("loading the sample never replaces dates the user added", async (t) => {
  const mine = { ...birthday, repeat: false };
  const host = start(t, applyCountdown, { files: { "countdown.json": { items: [mine], pastMode: "hide" } } });
  const after = await host.call("countdown:restore-sample");
  assert.deepEqual(after.items.map((item) => item.title), ["Birthday"]);
});

test("the sample still loads into an empty list", async (t) => {
  const host = start(t, applyCountdown, { files: { "countdown.json": { items: [] } } });
  const after = await host.call("countdown:restore-sample");
  assert.ok(after.items.length > 0);
  assert.equal(after.sample, true);
});
