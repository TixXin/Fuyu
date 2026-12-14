import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { SLOT_THEME } from "../../../packages/plugin-base/src/protocol.mjs";
import { FakeClock } from "../../../packages/plugin-base/src/testing/clock.mjs";
import { OFFICIAL_ICONS, check, findGlyph, installPackage, pack, renderIcon } from "../../../packages/plugin-cli/src/index.mjs";
import { review } from "../../../packages/plugin-review/src/index.mjs";
import { messagesV1 } from "../../../packages/plugin-services/src/index.mjs";
import {
  DEFAULT_SETTINGS,
  activeDueKinds,
  advanceHealth,
  applySettingsPatch,
  completeEyeRest,
  createInitialState,
  formatCountdown,
  isWaterGoalMet,
  logWaterCup,
  markStoodUp,
  nextUpcoming,
  normalizeSettings,
  pauseReasonOf,
  remainingForKind,
  setManualPaused,
  snoozeReminder,
  startEyeRest,
} from "../../../plugins/v3/official/health-reminders/src/model.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/health-reminders", import.meta.url));
const scratch = mkdtempSync(join(tmpdir(), "fuyu-health-reminders-"));
after(() => rmSync(scratch, { recursive: true, force: true }));

const T0 = Date.parse("2026-12-07T09:00:00");
const MIN = 60_000;

function advanceMinutes(state, settings, startAt, minutes, context = {}) {
  let current = state;
  let now = startAt;
  const triggered = [];
  for (let i = 0; i < minutes; i += 1) {
    now += MIN;
    const step = advanceHealth(current, settings, now, context);
    current = step.state;
    triggered.push(...step.triggered);
  }
  return { state: current, now, triggered };
}

test("normalizeSettings clamps invalid values and preserves partial updates", () => {
  const normalized = normalizeSettings({
    sedentary: { enabled: false, intervalMinutes: 999, idleResetMinutes: 0, snoozeMinutes: -5 },
    water: { intervalMinutes: 5, dailyGoalCups: 50, cupMl: 9999, quietAfterGoal: false },
    eyeCare: { intervalMinutes: 2, restSeconds: 5, snoozeMinutes: 99 },
    pauseOnQuiet: false,
    sound: true,
    showInBar: true,
    barMetric: "water",
  });
  assert.deepEqual(normalized.sedentary, {
    enabled: false,
    intervalMinutes: 180,
    idleResetMinutes: 1,
    snoozeMinutes: 1,
  });
  assert.deepEqual(normalized.water, {
    enabled: true,
    intervalMinutes: 15,
    dailyGoalCups: 20,
    cupMl: 600,
    snoozeMinutes: 10,
    quietAfterGoal: false,
  });
  assert.deepEqual(normalized.eyeCare, {
    enabled: true,
    intervalMinutes: 5,
    restSeconds: 10,
    snoozeMinutes: 30,
  });
  assert.equal(normalized.pauseOnQuiet, false);
  assert.equal(normalized.sound, true);
  assert.equal(normalized.showInBar, true);
  assert.equal(normalized.barMetric, "water");

  const patched = applySettingsPatch(DEFAULT_SETTINGS, {
    water: { dailyGoalCups: 6 },
    showInBar: true,
  });
  assert.equal(patched.water.dailyGoalCups, 6);
  assert.equal(patched.water.intervalMinutes, DEFAULT_SETTINGS.water.intervalMinutes);
  assert.equal(patched.sedentary.intervalMinutes, DEFAULT_SETTINGS.sedentary.intervalMinutes);
  assert.equal(patched.showInBar, true);
});

test("sedentary reminder fires after interval, supports snooze and stand up, and resets on idle or lock", () => {
  const settings = applySettingsPatch(DEFAULT_SETTINGS, {
    sedentary: { enabled: true, intervalMinutes: 30, idleResetMinutes: 5, snoozeMinutes: 10 },
    water: { enabled: false },
    eyeCare: { enabled: false },
  });
  const initial = createInitialState(T0);

  const ran = advanceMinutes(initial, settings, T0, 30);
  assert.deepEqual(ran.triggered, ["sedentary"]);
  assert.deepEqual(activeDueKinds(ran.state, settings), ["sedentary"]);
  assert.equal(remainingForKind(ran.state, settings, "sedentary", ran.now), 0);

  const snoozed = snoozeReminder(ran.state, settings, "sedentary", ran.now);
  assert.deepEqual(activeDueKinds(snoozed, settings), []);
  assert.equal(remainingForKind(snoozed, settings, "sedentary", ran.now), 10 * MIN);

  const afterSnooze = advanceMinutes(snoozed, settings, ran.now, 10);
  assert.deepEqual(afterSnooze.triggered, ["sedentary"]);

  const stood = markStoodUp(afterSnooze.state, afterSnooze.now);
  assert.equal(stood.standsToday, 1);
  assert.equal(stood.sedentary.elapsedMs, 0);
  assert.equal(stood.sedentary.dueAt, null);

  const working = advanceMinutes(stood, settings, afterSnooze.now, 18);
  assert.equal(working.state.sedentary.elapsedMs, 18 * MIN);

  const idleRes = advanceHealth(working.state, settings, working.now + MIN, { idleSeconds: 300 });
  assert.equal(idleRes.resetByAway, true);
  assert.equal(idleRes.state.away, true);
  assert.equal(idleRes.state.sedentary.elapsedMs, 0);
  assert.equal(pauseReasonOf(idleRes.state, settings), "away");

  const back = advanceHealth(idleRes.state, settings, working.now + 2 * MIN, { idleSeconds: 0 });
  assert.equal(back.state.away, false);
  assert.equal(back.state.sedentary.elapsedMs, MIN);

  const locked = advanceHealth(back.state, settings, working.now + 3 * MIN, { locked: true });
  assert.equal(locked.resetByAway, true);
  assert.equal(locked.state.locked, true);
  assert.equal(locked.state.sedentary.elapsedMs, 0);
  assert.equal(pauseReasonOf(locked.state, settings), "locked");
});

test("water reminder tracks cups, supports +1 and -1, mutes after daily goal, and resets next day", () => {
  const settings = applySettingsPatch(DEFAULT_SETTINGS, {
    sedentary: { enabled: false },
    water: { enabled: true, intervalMinutes: 45, dailyGoalCups: 2, quietAfterGoal: true, snoozeMinutes: 10 },
    eyeCare: { enabled: false },
  });
  let state = createInitialState(T0);

  const due = advanceMinutes(state, settings, T0, 45);
  assert.deepEqual(due.triggered, ["water"]);
  state = logWaterCup(due.state, settings, 1, due.now);
  assert.equal(state.water.cupsToday, 1);
  assert.equal(state.water.elapsedMs, 0);
  assert.equal(isWaterGoalMet(state, settings), false);

  state = logWaterCup(state, settings, 1, due.now + MIN);
  assert.equal(state.water.cupsToday, 2);
  assert.equal(isWaterGoalMet(state, settings), true);

  const muted = advanceMinutes(state, settings, due.now + MIN, 60);
  assert.deepEqual(muted.triggered, []);
  assert.equal(remainingForKind(muted.state, settings, "water", muted.now), null);

  const decremented = logWaterCup(muted.state, settings, -1, muted.now);
  assert.equal(decremented.water.cupsToday, 1);

  const nextDayAt = T0 + 24 * 60 * MIN;
  const rolled = advanceHealth(decremented, settings, nextDayAt);
  assert.equal(rolled.state.water.cupsToday, 0);
  assert.equal(rolled.state.standsToday, 0);
  assert.equal(rolled.state.eyeRestsToday, 0);
});

test("eye-care non-blocking mode supports rest countdown, completion, and snooze", () => {
  const settings = applySettingsPatch(DEFAULT_SETTINGS, {
    sedentary: { enabled: false },
    water: { enabled: false },
    eyeCare: { enabled: true, intervalMinutes: 20, restSeconds: 20, snoozeMinutes: 5 },
  });
  const initial = createInitialState(T0);

  const due = advanceMinutes(initial, settings, T0, 20);
  assert.deepEqual(due.triggered, ["eyeCare"]);
  assert.deepEqual(activeDueKinds(due.state, settings), ["eyeCare"]);

  const resting = startEyeRest(due.state, settings, due.now);
  assert.equal(resting.eyeCare.dueAt, null);
  assert.equal(resting.eyeCare.restingUntil, due.now + 20_000);
  assert.equal(remainingForKind(resting, settings, "eyeCare", due.now + 5_000), 15_000);

  const finished = advanceHealth(resting, settings, due.now + 20_000);
  assert.equal(finished.state.eyeCare.restingUntil, null);
  assert.equal(finished.state.eyeRestsToday, 1);
  assert.deepEqual(finished.triggered, []);

  const manualDone = completeEyeRest(finished.state, due.now + 25_000);
  assert.equal(manualDone.eyeRestsToday, 2);
});

test("quiet fullscreen mode and manual pause freeze timers and defer notifications without stealing focus", () => {
  const settings = applySettingsPatch(DEFAULT_SETTINGS, {
    sedentary: { enabled: true, intervalMinutes: 10, idleResetMinutes: 5, snoozeMinutes: 5 },
    water: { enabled: false },
    eyeCare: { enabled: true, intervalMinutes: 10, restSeconds: 20, snoozeMinutes: 5 },
    pauseOnQuiet: true,
  });
  let state = createInitialState(T0);

  const beforeGame = advanceMinutes(state, settings, T0, 8);
  assert.equal(beforeGame.state.sedentary.elapsedMs, 8 * MIN);

  const inGame = advanceMinutes(beforeGame.state, settings, beforeGame.now, 15, { quiet: true });
  assert.deepEqual(inGame.triggered, []);
  assert.equal(inGame.state.sedentary.elapsedMs, 8 * MIN);
  assert.equal(inGame.state.eyeCare.elapsedMs, 8 * MIN);
  assert.equal(pauseReasonOf(inGame.state, settings), "quiet");

  const afterGame = advanceMinutes(inGame.state, settings, inGame.now, 2, { quiet: false });
  assert.deepEqual(afterGame.triggered, ["sedentary", "eyeCare"]);

  const paused = setManualPaused(afterGame.state, true, afterGame.now);
  assert.equal(pauseReasonOf(paused, settings), "manual");
  const pausedStep = advanceHealth(paused, settings, afterGame.now + MIN);
  assert.deepEqual(pausedStep.triggered, []);
});

test("nextUpcoming and formatCountdown format bar metrics cleanly", () => {
  const settings = applySettingsPatch(DEFAULT_SETTINGS, {
    sedentary: { enabled: true, intervalMinutes: 45 },
    water: { enabled: true, intervalMinutes: 60 },
    eyeCare: { enabled: true, intervalMinutes: 20 },
  });
  const state = createInitialState(T0);
  const upcoming = nextUpcoming(state, settings, T0);
  assert.deepEqual(upcoming, { kind: "eyeCare", remainingMs: 20 * MIN });
  assert.equal(formatCountdown(20 * MIN), "20:00");
  assert.equal(formatCountdown(65 * MIN), "1h 05m");
  assert.equal(formatCountdown(12_300), "00:13");
});

test("@fuyu/health-reminders passes strict check, icon, CSS theme, pack, review, and live host RPC", async () => {
  assert.equal(existsSync(join(PLUGIN_DIR, "dist")), false);
  assert.equal(existsSync(join(PLUGIN_DIR, "build")), false);

  const checkResult = await check(PLUGIN_DIR, { official: true, listing: "error" });
  assert.equal(checkResult.ok, true, JSON.stringify(checkResult.errors));
  assert.deepEqual(checkResult.errors, []);
  assert.deepEqual(checkResult.warnings, []);

  const iconMeta = OFFICIAL_ICONS["@fuyu/health-reminders"];
  assert.ok(iconMeta);
  const iconSvg = readFileSync(join(PLUGIN_DIR, "assets/icon.svg"), "utf8").replaceAll("\r\n", "\n");
  assert.equal(renderIcon({ body: (await findGlyph(iconMeta.glyph)).body, color: iconMeta.color }), iconSvg);

  for (const cssName of ["src/styles.css", "src/settings.css"]) {
    const css = readFileSync(join(PLUGIN_DIR, cssName), "utf8");
    const stripped = css.replace(/light-dark\([^()]*\)/gi, "light-dark()");
    assert.doesNotMatch(stripped, /#[0-9a-f]{3,8}\b|rgba?\(|hsla?\(/i, cssName);
    const vars = [...css.matchAll(/var\(\s*(--[\w-]+)/g)].map(([, name]) => name);
    assert.ok(vars.some((name) => SLOT_THEME.includes(name)), cssName);
  }

  const outDir = join(scratch, "built");
  const packDir = join(scratch, "packed");
  const packed = await pack(PLUGIN_DIR, { official: true, outDir, packDir });
  assert.equal(packed.manifest.name, "@fuyu/health-reminders");

  const report = review({ oldDir: null, newDir: PLUGIN_DIR, newBuilt: packed.outDir });
  assert.notEqual(report.tier, "red");
  assert.deepEqual(report.summary.network.undeclared, []);

  const hostDir = join(scratch, "host-data");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });

  let host = null;
  let provider = null;
  try {
    host = await startHost({ dir: hostDir, appVersion: "0.4.0" });
    provider = host.ctx.services.provide(messagesV1, {
      sources: async () => ({ sources: [] }),
      notify: async () => ({ shown: true, receivedAt: Date.now() }),
      clear: async () => ({ ok: true }),
    });
    await host.settle();
    const call = (method, params) => host.ctx.clients.call("@fuyu/health-reminders", method, params);
    const snap = await call("snapshot");
    assert.equal(snap.settings.water.dailyGoalCups, 8);
    assert.equal(snap.state.water.cupsToday, 0);

    const afterCup = await call("logWater", { delta: 1 });
    assert.equal(afterCup.state.water.cupsToday, 1);

    const afterStand = await call("stand");
    assert.equal(afterStand.state.standsToday, 1);

    const afterEye = await call("completeEyeRest");
    assert.equal(afterEye.state.eyeRestsToday, 1);

    const afterQuiet = await call("reportQuiet", { quiet: true });
    assert.equal(afterQuiet.state.quiet, true);

    const afterConfig = await call("setSettings", { showInBar: true, water: { dailyGoalCups: 6 } });
    assert.equal(afterConfig.settings.showInBar, true);
    assert.equal(afterConfig.settings.water.dailyGoalCups, 6);
  } finally {
    if (provider) await provider.dispose();
    if (host) await host.stop();
  }
});

test("@fuyu/health-reminders uses segmented deadline timeouts without 1s host polling and projects live UI countdown", async () => {
  const settings = applySettingsPatch(DEFAULT_SETTINGS, {
    sedentary: { enabled: true, intervalMinutes: 30 },
    water: { enabled: false },
    eyeCare: { enabled: true, intervalMinutes: 20, restSeconds: 20 },
  });
  const initial = createInitialState(T0);
  assert.equal(remainingForKind(initial, settings, "sedentary", T0 + 17_000), 30 * MIN - 17_000);
  const paused = setManualPaused(initial, true, T0);
  assert.equal(remainingForKind(paused, settings, "sedentary", T0 + 17_000), 30 * MIN);

  const packed = await pack(PLUGIN_DIR, {
    official: true,
    outDir: join(scratch, "built-sched"),
    packDir: join(scratch, "packed-sched"),
  });
  const hostDir = join(scratch, "host-sched");
  mkdirSync(hostDir, { recursive: true });
  installPackage(packed.file, { dir: hostDir, source: "market", official: true, expectedSha256: packed.sha256 });

  const baseClock = new FakeClock(T0);
  let wakeups = 0;
  const realDateNow = Date.now;
  const clock = {
    now: () => baseClock.now(),
    setTimeout: (fn, ms, ...args) =>
      baseClock.setTimeout((...inner) => {
        wakeups += 1;
        fn(...inner);
      }, ms, ...args),
    setInterval: (fn, ms, ...args) =>
      baseClock.setInterval((...inner) => {
        wakeups += 1;
        fn(...inner);
      }, ms, ...args),
    clearTimeout: (handle) => baseClock.clearTimeout(handle),
    clearInterval: (handle) => baseClock.clearInterval(handle),
  };

  Date.now = () => baseClock.now();
  let host = null;
  let provider = null;
  try {
    const notices = [];
    host = await startHost({ dir: hostDir, appVersion: "0.4.0", clock, enableWorkerPool: false, memorySampling: false });
    provider = host.ctx.services.provide(messagesV1, {
      sources: async () => ({ sources: [] }),
      notify: async (notice) => {
        notices.push(notice);
        return { shown: true, receivedAt: Date.now() };
      },
      clear: async () => ({ ok: true }),
    });
    await host.settle();
    const call = (method, params) => host.ctx.clients.call("@fuyu/health-reminders", method, params);

    wakeups = 0;
    await baseClock.advance(10 * MIN);
    assert.ok(wakeups <= 12, `expected <= 12 wakeups in 10m, got ${wakeups}`);
    assert.equal(notices.length, 0);

    await baseClock.advance(45_000);
    const afterWater = await call("logWater", { delta: 1 });
    assert.equal(afterWater.state.sedentary.elapsedMs, 10 * MIN + 45_000);

    await baseClock.advance(9 * MIN + 15_000);
    assert.equal(notices.length, 1);
    assert.match(notices[0].source, /:eyeCare$/);

    const resting = await call("startEyeRest");
    assert.equal(resting.state.eyeCare.restingUntil, baseClock.now() + 20_000);
    await baseClock.advance(20_000);
    const rested = await call("snapshot");
    assert.equal(rested.state.eyeCare.restingUntil, null);
    assert.equal(rested.state.eyeRestsToday, 1);
  } finally {
    Date.now = realDateNow;
    if (provider) await provider.dispose();
    if (host) await host.stop();
  }
});
