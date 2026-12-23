import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { MOBILE_GATEWAY_PLUGIN, remindersV1, timersV1 } from "@fuyu/plugin-services";
import { pluginName } from "../../../../../../packages/plugin-base/src/app/pluginNames.mjs";
import { trustedGatewayEntry } from "../../plugin-kernel/host/callerLayer.mjs";
import { readReminder } from "../reminderParams.ts";
import { isShown, nextDueIn } from "../timers.ts";
import { describeRestore } from "../../../../../../packages/plugin-base/src/host/data-file.mjs";
import { createTimerClock } from "./clock.mjs";
import { DATA_FILE, openTimersFile } from "./dataFile.mjs";
import { createStandby, FINAL_CODES, mergeRecords } from "./standby.mjs";
import { adoptTimers, changeTimer, dismissRung, removeTimer, ringDue, startTimer, timersError } from "./rules.mjs";

export const name = "timer";
export const inject = { island: { required: false } };
export const RECHECK_MS = 60_000;
const RETELL_MS = [1000, 5000, 30_000, 60_000];

function islandOf(ctx) {
  const island = ctx.island;
  return island && typeof island.notify === "function" ? island : null;
}

export function actorOf(ctx, caller) {
  const plugin = caller?.plugin;
  if (plugin !== MOBILE_GATEWAY_PLUGIN || caller?.window) return plugin;
  const entry = ctx.loader ? [...ctx.loader.entries()].find((item) => item.options?.id === plugin) : null;
  return trustedGatewayEntry(entry) ? undefined : plugin;
}

export function apply(ctx) {
  const file = pathToFileURL(join(ctx.dataDir, DATA_FILE));
  const logger = ctx.logger("timer");
  const store = openTimersFile(file);
  const clock = createTimerClock();
  const loaded = store.load();
  if (loaded.problem) {
    logger.warn(describeRestore(fileURLToPath(file), loaded));
  }
  let timers = clock.settle(loaded.timers).timers;
  let counter = 0;
  let alarm = null;
  let told = "";
  let telling = 0;
  let unheard = false;
  let retelling = null;
  let overdueAtStart = (nextDueIn(timers, Date.now()) ?? 1) <= 0;

  function tellKernel(fresh, failures = 0) {
    const ringing = timers.filter((timer) => timer.alerted && isShown(timer)).map(({ id, durationMs }) => ({ id, durationMs }));
    const key = ringing.map((timer) => timer.id).join("\n");
    if (key === told && !fresh) return;
    told = key;
    telling += 1;
    const turn = telling;
    if (retelling) void retelling();
    retelling = null;
    unheard = ringing.length > 0 && (fresh || unheard);
    void ctx.rust.call("timers.ringing", { timers: ringing, fresh: unheard }).then(
      () => {
        if (turn === telling) unheard = false;
      },
      (error) => {
        if (turn !== telling || FINAL_CODES.has(error?.code)) return;
        logger.warn(`could not tell Fuyu which timers are ringing, trying again: ${error?.message ?? error}`);
        told = null;
        retelling = ctx.setTimeout(() => {
          retelling = null;
          tellKernel(false, failures + 1);
        }, RETELL_MS[Math.min(failures, RETELL_MS.length - 1)]);
      },
    ).catch(() => null);
  }

  function save() {
    try {
      store.save(timers);
    } catch (error) {
      logger.error(`could not save the timers to ${fileURLToPath(file)}: ${error?.message ?? error}`);
    }
  }

  function takeRecords(records) {
    const next = mergeRecords(timers, records);
    if (next !== timers) {
      timers = next;
      save();
      provider.emit("changed", { timers, at: Date.now() });
    }
    told = null;
    if (standby.checkedIn()) {
      tellKernel(false);
      schedule();
    }
    return !store.unsaved() && !store.waiting();
  }

  function settled() {
    const missed = store.missed(timers);
    const { now, timers: next } = clock.settle(missed?.length ? [...timers, ...missed] : timers);
    if (missed || next !== timers) {
      timers = next;
      save();
      provider.emit("changed", { timers, at: now });
      standby.tell();
      if (missed) {
        tellKernel(false);
        schedule();
      }
    }
    return now;
  }

  function commit(next, now, due = []) {
    timers = clock.settle(next).timers;
    save();
    for (const timer of due) provider.emit("due", { timer, at: now });
    provider.emit("changed", { timers, at: now });
    tellKernel(due.some(isShown) && !overdueAtStart);
    overdueAtStart = false;
    standby.tell();
    schedule();
  }

  function schedule() {
    if (alarm) void alarm();
    alarm = null;
    if (!standby.checkedIn()) return;
    if (!store.waiting() && !store.unsaved() && !timers.some((timer) => timer.runningSince !== null && !timer.alerted)) return;
    alarm = ctx.setTimeout(ring, Math.min(RECHECK_MS, nextDueIn(timers, Date.now()) ?? RECHECK_MS));
  }

  function ring() {
    alarm = null;
    const now = settled();
    const rung = ringDue(timers, now);
    if (rung.due.length > 0) return commit(rung.timers, now, rung.due);
    if (store.unsaved()) save();
    schedule();
  }

  function nextId(now) {
    let id;
    do {
      counter += 1;
      id = `${now.toString(36)}-${counter}`;
    } while (timers.some((timer) => timer.id === id));
    return id;
  }

  function change(method, params, caller) {
    const now = settled();
    const next = changeTimer(timers, method, params, now, actorOf(ctx, caller));
    if (next.timers !== timers) commit(next.timers, now);
    return { timer: next.timer };
  }

  const provider = ctx.services.provide(timersV1, {
    list: () => {
      const at = settled();
      return { timers, at };
    },
    start: (params, caller) => {
      const now = settled();
      const next = startTimer(timers, params, now, nextId(now), actorOf(ctx, caller));
      commit(next.timers, now);
      return { timer: next.timer };
    },
    pause: (params, caller) => change("pause", params, caller),
    resume: (params, caller) => change("resume", params, caller),
    extend: (params, caller) => change("extend", params, caller),
    remove: (params, caller) => {
      const now = settled();
      const next = removeTimer(timers, params, actorOf(ctx, caller));
      if (next.length === timers.length) return { removed: false };
      commit(next, now);
      return { removed: true };
    },
    dismissRinging: (params, caller) => {
      const now = settled();
      const next = dismissRung(timers, actorOf(ctx, caller));
      const removed = timers.length - next.length;
      if (removed > 0) commit(next, now);
      return { removed };
    },
    adopt: (params, caller) => {
      const now = settled();
      const next = adoptTimers(timers, params, now, caller?.plugin);
      if (next.added > 0) commit(next.timers, now, next.due);
      return { timers, added: next.added, at: now };
    },
  });

  ctx.services.provide(remindersV1, {
    push: async (params, caller) => {
      const reminder = readReminder(params);
      if (!reminder) throw timersError("bad-params", "reminders/v1 push needs an id, a source, a known icon and a title");
      const source = reminder.source.trim();
      const pluginId = typeof caller?.plugin === "string" && caller.plugin ? caller.plugin : source || name;
      const named = pluginName(ctx, pluginId);
      const pushed = await ctx.rust.call("reminders.push", { pluginId, reminder, ...(named ? { pluginName: named } : {}) }).catch((error) => {
        if (error?.code === "rate-limited") throw timersError("rate-limited", error.message);
        return null;
      });
      if (pushed?.route === "system") return { shown: pushed.shown };
      const island = islandOf(ctx);
      if (!island) return { shown: false };
      const shown = await island.notify({
        source: source || pluginId,
        pluginId,
        title: reminder.title,
        body: reminder.detail ?? "",
        ...(reminder.snoozable ? { actions: ["snooze"] } : {}),
      });
      return { shown: shown === true };
    },
  });

  const standby = createStandby(ctx, {
    logger,
    timers: () => timers,
    take: takeRecords,
    ready: () => {
      overdueAtStart = (nextDueIn(timers, Date.now()) ?? 1) <= 0;
      tellKernel(false);
      schedule();
    },
  });

  ctx.rust.on("timers.acted", (message) => {
    const now = settled();
    const timer = timers.find((entry) => entry.id === message?.id && entry.alerted);
    if (!timer) return;
    if (message.action === "snooze") commit(changeTimer(timers, "extend", { id: timer.id }, now).timers, now);
    else commit(removeTimer(timers, { id: timer.id }), now);
  });

  if (timers !== loaded.timers) save();
  standby.tell();
  if (typeof ctx.effect === "function") {
    ctx.effect(() => () => {
      if (store.unsaved()) save();
      if (!store.waiting()) return;
      const missed = store.missed(timers);
      if (!missed) return;
      timers = clock.settle(missed.length ? [...timers, ...missed] : timers).timers;
      save();
    }, "timer.flush");
  }
}
