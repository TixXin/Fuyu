export const DIRECT_TIMEOUT_MS = 1500;
export const OVERALL_TIMEOUT_MS = 10_000;

export class RaceError extends Error {
  constructor(failures) {
    super(`no link could be opened (${failures.map((item) => `${item.kind}: ${item.reason}`).join("; ") || "no candidates"})`);
    this.name = "RaceError";
    this.code = "NO_LINK";
    this.failures = failures;
  }
}

function waitBudget(candidate, directTimeoutMs) {
  if (Number.isFinite(candidate.timeoutMs)) return candidate.timeoutMs;
  return candidate.kind === "relay" ? Infinity : directTimeoutMs;
}

export function raceLinks(candidates, { dial, close = () => {}, directTimeoutMs = DIRECT_TIMEOUT_MS, overallTimeoutMs = OVERALL_TIMEOUT_MS, schedule = setTimeout, cancel = clearTimeout } = {}) {
  return new Promise((resolve, reject) => {
    if (!candidates.length) {
      reject(new RaceError([]));
      return;
    }
    const state = candidates.map(() => ({ status: "pending", link: null, reason: "" }));
    const controllers = candidates.map(() => new AbortController());
    const timers = [];
    let done = false;

    const finish = (callback) => {
      done = true;
      for (const timer of timers) cancel(timer);
      callback();
    };

    const settle = () => {
      if (done) return;
      for (let i = 0; i < state.length; i++) {
        const entry = state[i];
        if (entry.status === "open") {
          finish(() => {
            state.forEach((other, j) => {
              if (j === i) return;
              if (other.status === "open") close(other.link);
              else controllers[j].abort();
            });
            resolve({ ...candidates[i], link: entry.link });
          });
          return;
        }
        if (entry.status === "pending") return;
      }
      if (state.every((entry) => entry.status === "failed")) {
        finish(() => reject(new RaceError(state.map((entry, i) => ({ kind: candidates[i].kind, url: candidates[i].url, reason: entry.reason })))));
      }
    };

    candidates.forEach((candidate, i) => {
      const budget = waitBudget(candidate, directTimeoutMs);
      if (Number.isFinite(budget)) {
        timers.push(schedule(() => {
          if (state[i].status === "pending") {
            state[i].status = "slow";
            settle();
          }
        }, budget));
      }
      Promise.resolve()
        .then(() => dial(candidate, controllers[i].signal))
        .then(
          (link) => {
            if (done) {
              close(link);
              return;
            }
            state[i].status = "open";
            state[i].link = link;
            settle();
          },
          (error) => {
            state[i].status = "failed";
            state[i].reason = error?.message ?? String(error);
            settle();
          },
        );
    });

    timers.push(schedule(() => {
      if (done) return;
      controllers.forEach((controller) => controller.abort());
      finish(() => reject(new RaceError(state.map((entry, i) => ({ kind: candidates[i].kind, url: candidates[i].url, reason: entry.reason || "timed out" })))));
    }, overallTimeoutMs));
  });
}
