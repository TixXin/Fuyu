import { performance } from "node:perf_hooks";

const realSetImmediate = globalThis.setImmediate;
const realSetTimeout = globalThis.setTimeout;
const QUIET_TURNS = 3;
const POLL_MS = 10;

export const turn = () => new Promise((resolve) => realSetImmediate(resolve));
const pause = (ms) => new Promise((resolve) => realSetTimeout(resolve, ms));

export class Busy {
  constructor() {
    this.pending = new Map();
  }

  track(label, work) {
    const promise = Promise.resolve(work);
    this.pending.set(promise, label);
    promise.then(
      () => this.pending.delete(promise),
      () => this.pending.delete(promise),
    );
    return promise;
  }

  get size() {
    return this.pending.size;
  }

  labels() {
    return [...this.pending.values()];
  }

  async quiet({ timeoutMs, before = null } = {}) {
    const until = performance.now() + timeoutMs;
    let calm = 0;
    while (calm < QUIET_TURNS) {
      if (performance.now() > until) {
        throw new Error(`the plugin is still busy after ${timeoutMs} ms: ${this.size > 0 ? `waiting on ${this.labels().join(", ")}` : "it keeps starting new work"}`);
      }
      if (before) await before();
      if (this.size > 0) {
        calm = 0;
        await Promise.race([Promise.allSettled([...this.pending.keys()]), pause(POLL_MS)]);
        continue;
      }
      await turn();
      calm += 1;
    }
  }
}
