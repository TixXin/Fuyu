const MIN_INTERVAL_MS = 1;

function delayOf(ms) {
  const value = Number(ms);
  return Number.isFinite(value) && value > 0 ? value : 0;
}

export class FakeClock {
  constructor(now = Date.now()) {
    this.time = now;
    this.queue = [];
    this.count = 0;
    this.settle = async () => {};
  }

  now() {
    return this.time;
  }

  setTimeout(callback, ms, ...args) {
    return this.schedule(callback, ms, args, false);
  }

  setInterval(callback, ms, ...args) {
    return this.schedule(callback, ms, args, true);
  }

  clearTimeout(handle) {
    this.queue = this.queue.filter((timer) => timer !== handle);
  }

  clearInterval(handle) {
    this.clearTimeout(handle);
  }

  schedule(callback, ms, args, repeat) {
    if (typeof callback !== "function") throw new TypeError("a timer needs a callback function");
    const delay = repeat ? Math.max(MIN_INTERVAL_MS, delayOf(ms)) : delayOf(ms);
    const timer = { id: ++this.count, at: this.time + delay, delay, repeat, callback, args };
    this.queue.push(timer);
    return timer;
  }

  first() {
    let found = null;
    for (const timer of this.queue) {
      if (!found || timer.at < found.at || (timer.at === found.at && timer.id < found.id)) found = timer;
    }
    return found;
  }

  timers() {
    return [...this.queue]
      .sort((a, b) => a.at - b.at || a.id - b.id)
      .map(({ id, at, delay, repeat }) => ({ id, at, delay, repeat, dueIn: at - this.time }));
  }

  pending() {
    return this.queue.length;
  }

  fire(timer) {
    this.time = Math.max(this.time, timer.at);
    if (timer.repeat) timer.at += timer.delay;
    else this.clearTimeout(timer);
    timer.callback(...timer.args);
  }

  async advance(ms) {
    const step = Number(ms);
    if (!Number.isFinite(step) || step < 0) throw new RangeError(`advance takes milliseconds, 0 or more, not ${ms}`);
    const until = this.time + step;
    for (let timer = this.first(); timer && timer.at <= until; timer = this.first()) {
      this.fire(timer);
      await this.settle();
    }
    this.time = until;
    await this.settle();
  }

  async runDue() {
    await this.advance(0);
  }

  async next() {
    const timer = this.first();
    if (!timer) return false;
    await this.advance(timer.at - this.time);
    return true;
  }

  async runAll({ limit = 1000 } = {}) {
    for (let runs = 0; runs < limit; runs += 1) {
      if (!(await this.next())) return runs;
    }
    throw new Error(`${this.queue.length} timer(s) still pending after ${limit} runs: an interval that never stops keeps runAll going; use advance(ms)`);
  }
}
