import { sleepSync } from "./queue.mjs";
import { channelOf, sshOptions } from "./ssh-options.mjs";

const TRANSIENT = /Session open refused by peer|Connection reset|Connection closed by|kex_exchange_identification|Broken pipe|mux_client_request_session|unable to generate token/i;
export const RETRY_PATIENCE_MS = 5 * 60_000;
const FIRST_DELAY_MS = 2000;
const LONGEST_DELAY_MS = 30_000;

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

export function retrySync(attempt, { link = connection(), host = "remote", log = console.log, sleep = sleepSync, now = Date.now, patience } = {}) {
  const next = backoff({ now, patience });
  let noted = false;
  for (;;) {
    const result = attempt(link.options);
    if (result.status === 0 || !isTransient(result.stderr)) return result;
    const wait = next();
    if (wait === null) return { ...result, transient: true };
    if (!noted) log(`[heavy:remote] ${host} 暂时连不上（连接被重置或会话被拒），换一条共享连接退避重试…`);
    noted = true;
    sleep(wait);
    link.rotate();
  }
}
