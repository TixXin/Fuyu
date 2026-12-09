import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { startHost } from "../../../packages/plugin-base/src/host/kernel.mjs";
import { commandsV1 } from "../../../packages/plugin-base/src/services.mjs";
import { build, registerDevEntry } from "../../../packages/plugin-cli/src/index.mjs";
import { messagesV1, systemContextV1, timersV1, todosV1 } from "../../../packages/plugin-services/src/index.mjs";
import { Heartbeat, WAKE_GAP_MS } from "../../../plugins/v3/official/pomodoro/src/away.ts";
import { DEFAULT_SETTINGS, normalizeStored, settingsOf } from "../../../plugins/v3/official/pomodoro/src/model.ts";

const PLUGIN_DIR = fileURLToPath(new URL("../../../plugins/v3/official/pomodoro", import.meta.url));
const ID = "@fuyu/pomodoro";
const FOCUS_MS = 25 * 60_000;
const scratch = mkdtempSync(join(tmpdir(), "fuyu-pomodoro-away-"));
const realNow = Date.now;
let skew = 0;
Date.now = () => realNow() + skew;
after(() => {
  Date.now = realNow;
  rmSync(scratch, { recursive: true, force: true });
});

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function until(check, ms = 3000) {
  const start = realNow();
  while (realNow() - start < ms) {
    if (await check()) return true;
    await sleep(10);
  }
  return check();
}

test("the heartbeat finds where the computer fell asleep, and forgets it after a pause or a minute", () => {
  const heart = new Heartbeat();
  heart.beat(1_000, 60_000);
  heart.beat(2_000, 59_000);
  assert.equal(heart.sleptFrom(3_000), null);
  assert.deepEqual(heart.sleptFrom(2_000 + WAKE_GAP_MS + 1), { at: 2_000, left: 59_000 });
  heart.beat(400_000, 0);
  heart.beat(401_000, 0);
  assert.deepEqual(heart.sleptFrom(401_500), { at: 2_000, left: 59_000 });
  for (let at = 402_000; at <= 461_000; at += 1_000) heart.beat(at, 0);
  assert.equal(heart.sleptFrom(461_500), null);
  heart.beat(500_000, 10_000);
  heart.reset();
  assert.equal(heart.sleptFrom(900_000), null);
});

test("pausing while away is on by default, also for data saved before it existed", () => {
  assert.equal(DEFAULT_SETTINGS.pauseWhenAway, true);
  const old = normalizeStored({ date: "2026-12-03", rounds: 2, activeTimerId: "t-1", phase: "focus" }, "2026-12-03");
  assert.equal(settingsOf(old).pauseWhenAway, true);
  assert.deepEqual([old.plannedMs, old.awayPaused], [null, null]);
  const saved = normalizeStored({ activeTimerId: "t-1", plannedMs: FOCUS_MS, awayPaused: "sleep", pauseWhenAway: false }, "2026-12-03");
  assert.deepEqual([saved.plannedMs, saved.awayPaused, saved.pauseWhenAway], [FOCUS_MS, "sleep", false]);
  const idle = normalizeStored({ plannedMs: FOCUS_MS, awayPaused: "lock" }, "2026-12-03");
  assert.deepEqual([idle.plannedMs, idle.awayPaused], [null, null]);
});

function fakeTimers() {
  const items = new Map();
  let seq = 0;
  let provider = null;
  const list = () => ({ timers: [...items.values()].map((timer) => ({ ...timer })), at: Date.now() });
  const changed = () => provider?.emit("changed", list());
  const elapsed = (timer) => timer.elapsedMs + (timer.runningSince === null ? 0 : Date.now() - timer.runningSince);
  const impl = {
    list: async () => list(),
    start: async (params) => {
      seq += 1;
      const timer = { id: `t-${seq}`, kind: "countdown", durationMs: params.durationMs, elapsedMs: 0, runningSince: Date.now(), alerted: false, hidden: true, owner: ID };
      items.set(timer.id, timer);
      queueMicrotask(changed);
      return { timer: { ...timer } };
    },
    pause: async ({ id }) => {
      const timer = items.get(id);
      timer.elapsedMs = Math.min(timer.durationMs, elapsed(timer));
      timer.runningSince = null;
      queueMicrotask(changed);
      return { timer: { ...timer } };
    },
    resume: async ({ id }) => {
      const timer = items.get(id);
      timer.runningSince = Date.now();
      queueMicrotask(changed);
      return { timer: { ...timer } };
    },
    extend: async () => ({}),
    remove: async ({ id }) => {
      const removed = items.delete(id);
      queueMicrotask(changed);
      return { removed };
    },
    dismissRinging: async () => ({ removed: 0 }),
    adopt: async () => list(),
  };
  return {
    items,
    impl,
    bind(next) {
      provider = next;
    },
    fire(id) {
      const timer = items.get(id);
      Object.assign(timer, { elapsedMs: timer.durationMs, runningSince: null, alerted: true });
      provider.emit("due", { timer: { ...timer }, at: Date.now() });
    },
  };
}

test("a focus round pauses when the screen locks or the computer sleeps, gets the slept time back, and offers to resume", async () => {
  const hostDir = join(scratch, "host");
  mkdirSync(hostDir, { recursive: true });
  const built = await build(PLUGIN_DIR, { official: true, allowExperimental: true, outDir: join(scratch, "built") });
  assert.deepEqual(built.manifest.fuyu.experimental ?? [], []);
  registerDevEntry(join(hostDir, "plugins.yml"), ID, built.outDir);

  const timers = fakeTimers();
  const notices = [];
  const interest = [];
  const host = await startHost({ dir: hostDir, appVersion: "0.4.0", locale: "en" });
  try {
    timers.bind(host.ctx.services.provide(timersV1, timers.impl));
    host.ctx.services.provide(todosV1, {
      list: async () => ({ date: "2026-12-03", todos: [{ id: "todo-1", title: "Write report", completed: false }] }),
      days: async () => ({ days: [] }),
      add: async () => ({}),
      update: async () => ({}),
      remove: async () => ({}),
      note: async () => ({ date: "2026-12-03", note: "" }),
      setNote: async () => ({}),
    });
    const messages = host.ctx.services.provide(messagesV1, {
      sources: async () => ({ sources: [] }),
      notify: async (notice) => {
        notices.push(notice);
        return { shown: true, receivedAt: Date.now() };
      },
      clear: async () => ({ ok: true }),
    });
    const context = host.ctx.services.provide(systemContextV1, {
      snapshot: async () => ({ app: null, idle: { idle: false, seconds: 0 }, locked: false, power: {}, network: { online: true, kind: null, metered: null }, displays: { count: 1, primary: null } }),
    });
    context.onInterest((events) => interest.push([...events].sort()));
    await host.settle();
    assert.equal(host.status().find((item) => item.id === ID)?.state, "running");

    let commands;
    await host.ctx.plugin({
      name: "away-inspector",
      apply(ctx) {
        commands = ctx.services.get(commandsV1);
      },
    });
    const run = (command, args) => commands.run({ plugin: ID, command, args });
    const state = () => host.ctx.clients.call(ID, "snapshot");
    const active = () => [...timers.items.values()][0];
    assert.deepEqual(interest.at(-1) ?? [], [], "nothing is watched before a focus round starts");

    const started = await run("start", { todoId: "todo-1" });
    assert.equal(started.plannedMs, FOCUS_MS);
    assert.ok(await until(() => JSON.stringify(interest.at(-1)) === JSON.stringify(["lock", "sleep"])), "a focus round listens for lock and sleep");

    context.emit("lock", { locked: true });
    assert.ok(await until(() => active().runningSince === null), "locking the screen pauses the round");
    assert.equal((await state()).awayPaused, "lock");
    context.emit("lock", { locked: false });
    assert.ok(await until(() => notices.length === 1), "unlocking offers to resume");
    assert.equal(notices[0].title, "Focus paused while the screen was locked");
    assert.match(notices[0].body, /^Write report · \d\d:\d\d left$/);
    assert.deepEqual(notices[0].actions, ["Resume"]);
    messages.emit("action", { pluginId: ID, source: ID, action: "Resume" });
    assert.ok(await until(() => active().runningSince !== null), "the notice's button resumes the round");
    assert.ok(await until(async () => (await state()).awayPaused === null), "and forgets why it was paused");

    await sleep(1_200);
    const before = active();
    const leftBefore = before.durationMs - before.elapsedMs - (Date.now() - before.runningSince);
    skew += 30 * 60_000;
    await sleep(1_100);
    timers.fire(before.id);
    await sleep(50);
    assert.equal(notices.length, 1, "a round that ran out while asleep is not finished before the wake event");
    context.emit("sleep", { asleep: false });
    assert.ok(await until(() => !timers.items.has(before.id) && active()?.runningSince === null), "waking up puts the round back as it was before sleep, paused");
    const after = active();
    assert.ok(Math.abs(after.durationMs - leftBefore) < 2_500, `kept ${after.durationMs} ms of ${leftBefore} ms`);
    const slept = await state();
    assert.deepEqual([slept.phase, slept.awayPaused, slept.plannedMs, slept.rounds], ["focus", "sleep", FOCUS_MS, 0]);
    assert.ok(await until(() => notices.length === 2, 5_000), "with the screen unlocked, it offers to resume after waking");
    assert.equal(notices[1].title, "Focus paused while the computer slept");

    await run("pause");
    const off = await host.ctx.clients.call(ID, "set-settings", { pauseWhenAway: false });
    assert.equal(off.settings.pauseWhenAway, false);
    assert.deepEqual(interest.at(-1), [], "turning it off stops listening");
    await run("start");
    context.emit("lock", { locked: true });
    await sleep(50);
    assert.notEqual(active().runningSince, null, "with the setting off a locked screen does not pause");
    await run("stop");
  } finally {
    await host.stop();
  }
});
