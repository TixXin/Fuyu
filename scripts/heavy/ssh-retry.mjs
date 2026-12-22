import { sleepSync } from "./queue.mjs";
import { channelOf, sshOptions } from "./ssh-options.mjs";

const TRANSIENT = /Session open refused by peer|Connection reset|Connection closed by|kex_exchange_identification|Broken pipe|mux_client_request_session|unable to generate token/i;
export const RETRY_PATIENCE_MS = 5 * 60_000;
const FIRST_DELAY_MS = 2000;
const LONGEST_DELAY_MS = 30_000;
const STATUS_EVERY_MS = 30_000;
export const REFUSED = "暂时连不上（连接被重置或会话被拒），换一条共享连接退避重试";

export function isTransient(text) {
  return TRANSIENT.test(String(text ?? ""));
}

export function connection({ pick = sshOptions } = {}) {
  let avoid = [];
  let options = pick({ avoid });
  return {
    get options() {
      return options;
    },
    rotate() {
      const channel = channelOf(options);
      if (channel !== null) avoid = avoid.includes(channel) ? [channel] : [...avoid, channel];
      options = pick({ avoid });
      return options;
    },
  };
}

export function backoff({ now = Date.now, patience = RETRY_PATIENCE_MS } = {}) {
  const until = now() + patience;
  let delay = FIRST_DELAY_MS;
  return () => {
    const left = until - now();
    if (left <= 0) return null;
    const wait = Math.min(delay, left);
    delay = Math.min(delay * 2, LONGEST_DELAY_MS);
    return wait;
  };
}

export function statusNaps({ what, log = console.log, now = Date.now, patience = RETRY_PATIENCE_MS }) {
  const since = now();
  let due = since;
  const note = () => {
    if (now() < due) return;
    log(`[heavy:remote] ${what}，已等 ${Math.round((now() - since) / 1000)} 秒，最多再等 ${Math.max(0, Math.round((since + patience - now()) / 1000))} 秒…`);
    due = now() + STATUS_EVERY_MS;
  };
  return function* naps(wait) {
    let left = wait;
    note();
    while (left > 0) {
      const nap = Math.min(left, Math.max(1, due - now()));
      yield nap;
      left -= nap;
      note();
    }
  };
}

export function retrySync(attempt, { link = connection(), host = "remote", log = console.log, sleep = sleepSync, now = Date.now, patience = RETRY_PATIENCE_MS, budget = { left: patience } } = {}) {
  let began = null;
  let next;
  let naps;
  for (;;) {
    const result = attempt(link.options);
    const transient = result.status !== 0 && isTransient(result.stderr);
    if (transient && began === null) {
      began = now();
      next = backoff({ now, patience: budget.left });
      naps = statusNaps({ what: `${host} ${REFUSED}`, log, now, patience: budget.left });
    }
    const wait = transient ? next() : null;
    if (wait === null) {
      if (began !== null) budget.left = Math.max(0, budget.left - (now() - began));
      return transient ? { ...result, transient: true } : result;
    }
    for (const nap of naps(wait)) sleep(nap);
    link.rotate();
  }
}
