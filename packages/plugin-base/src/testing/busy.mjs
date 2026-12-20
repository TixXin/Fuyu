import { performance } from "node:perf_hooks";

const realSetImmediate = globalThis.setImmediate;
const realSetTimeout = globalThis.setTimeout;
const QUIET_TURNS = 3;
const POLL_MS = 10;
const MAX_CHURN_CYCLES = 25;

export const turn = () => new Promise((resolve) => realSetImmediate(resolve));
const pause = (ms) => new Promise((resolve) => realSetTimeout(resolve, ms));

export class Busy {
  constructor() {
    this.pending = new Map();
    this.completed = 0;
  }

  track(label, work) {
    const promise = Promise.resolve(work);
    this.pending.set(promise, label);
    const done = () => {
      this.pending.delete(promise);
      this.completed += 1;
    };
    promise.then(done, done);
    return promise;
  }

  get size() {
    return this.pending.size;
  }

  labels() {
    return [...this.pending.values()];
  }

  async quiet({ timeoutMs, before = null } = {}) {
    let calm = 0;
    let stallSince = null;
    let lastCompleted = this.completed;
    let churnStarted = null;
    let churnCycles = 0;
    while (calm < QUIET_TURNS) {
      if (before) await before();
      if (this.size > 0) {
        calm = 0;
        const now = performance.now();
        if (this.completed !== lastCompleted) {
          churnCycles += this.completed - lastCompleted;
          lastCompleted = this.completed;
          stallSince = now;
        } else if (stallSince === null) {
          stallSince = now;
        }
        if (churnStarted === null) churnStarted = now;
        if (now - stallSince > timeoutMs) {
          throw new Error(`the plugin is still busy after ${timeoutMs} ms: waiting on ${this.labels().join(", ")}`);
        }
        if (churnCycles >= MAX_CHURN_CYCLES && now - churnStarted > timeoutMs) {
          throw new Error(`the plugin is still busy after ${timeoutMs} ms: it keeps starting new work`);
        }
        await Promise.race([Promise.allSettled([...this.pending.keys()]), pause(POLL_MS)]);
        continue;
      }
      stallSince = null;
      lastCompleted = this.completed;
      await turn();
      calm += 1;
    }
  }
}
