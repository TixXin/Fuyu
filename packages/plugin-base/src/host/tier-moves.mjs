import { seamsIn } from "./seams.mjs";
import { TIER, restrictedEntry } from "./tiers.mjs";

const DISPOSED = 4;
const DISPOSE_WAIT_MS = 5_000;

export class Departures {
  constructor(onGone) {
    this.onGone = onGone;
    this.counts = new Map();
  }

  has(plugin) {
    return this.counts.has(plugin);
  }

  begin(plugin) {
    this.counts.set(plugin, (this.counts.get(plugin) ?? 0) + 1);
    return () => {
      const left = this.counts.get(plugin) - 1;
      if (left > 0) return void this.counts.set(plugin, left);
      this.counts.delete(plugin);
      this.onGone(plugin);
    };
  }
}

export function inThisHost(entry) {
  const fiber = entry?.innerFiber;
  return Boolean(fiber) && fiber.state !== DISPOSED;
}

export async function disposed(entries) {
  let timer = null;
  const late = new Promise((resolve) => (timer = setTimeout(resolve, DISPOSE_WAIT_MS)));
  const gone = entries.map(async ({ innerFiber }) => {
    while (innerFiber?.inertia) await innerFiber.inertia;
  });
  await Promise.race([Promise.allSettled(gone), late]);
  clearTimeout(timer);
}

export class TierMoves {
  constructor({ gate, pool, entryOf }) {
    Object.assign(this, { gate, pool, entryOf, ctx: null, bound: new Set(), leaving: new Set(), telling: null });
  }

  install(ctx) {
    this.ctx = ctx;
    const offInit = ctx.on("loader/entry-init", (entry) => {
      const update = entry.update;
      entry.update = (options, create, force) => {
        if (create && options?.[TIER] === "worker" && this.bound.has(options.id)) delete options[TIER];
        const task = update.call(entry, options, create, force);
        this.updated(entry);
        return task;
      };
    });
    const offStatus = ctx.on("internal/status", () => {
      for (const entry of this.leaving) {
        if (inThisHost(entry)) continue;
        this.leaving.delete(entry);
        this.tell();
      }
    });
    return () => {
      offInit();
      offStatus();
      clearImmediate(this.telling);
    };
  }

  updated(entry) {
    const tier = entry.options[TIER];
    const elsewhere = tier === "worker" || tier === "process";
    if (elsewhere && inThisHost(entry)) this.leaving.add(entry);
    if (elsewhere || this.pool?.holds(entry.options.id)) this.tell();
  }

  tell() {
    this.telling ??= setImmediate(() => {
      this.telling = null;
      this.ctx.emit("plugin-base/gate", null);
    });
  }

  holds(entry) {
    return !entry.options[TIER] && Boolean(this.pool?.holds(entry.options.id));
  }

  bringHome(plugin, reported) {
    const entry = this.entryOf(plugin);
    const seams = seamsIn(reported);
    if (seams.length === 0 || entry?.options[TIER] !== "worker" || restrictedEntry(entry.options)) return;
    this.bound.add(plugin);
    delete entry.options[TIER];
    this.ctx.logger(plugin).warn(`${plugin} uses ${seams.join(", ")}, which only the main plugin host has, so it moves there; list it in fuyu.inject to start there at once`);
    this.tell();
  }

  arrived(plugin) {
    const entry = this.entryOf(plugin);
    if (!entry || entry.options[TIER] || entry.options.disabled === true) return;
    if (entry.outerFiber || entry.innerFiber?.uid || this.gate.verdict(entry)) return;
    Promise.resolve(entry.update({}, false, true)).catch((error) => this.ctx.logger("gate").error(error));
  }
}
